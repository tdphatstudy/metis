//! Pictures inside a page: fetched on a few threads and decoded in a sandboxed worker of their
//! own, so that neither a slow server nor a hostile file ever holds up or ends the page.
use super::{exchange::Exchange, transfer::read_image};
use crate::{limits::Limits, protocol::Command, worker::Worker};
use anyhow::{Context, Result};
use metis_engine::media::{Frame, ImageRequest};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, MutexGuard,
    },
    time::Duration,
};

/// As many as a page can list.
pub const MOST: usize = 128;
const THREADS: usize = 4;
/// Encoded bytes one document may load for its pictures.
const DOCUMENT_BYTES: usize = 32 * 1024 * 1024;
/// Encoded pictures kept, so that a new size needs no new download.
const KEPT_BYTES: usize = 16 * 1024 * 1024;
/// The decoder ends after this long without work.
const IDLE: Duration = Duration::from_secs(5);
/// Files that may kill the decoder before the rest of a document goes without pictures.
const CRASHES: usize = 3;

type Key = (u64, u64);
pub enum Source {
    Bytes(Vec<u8>),
    Fetch(Box<Exchange>),
}
#[derive(Clone, Debug)]
pub struct Wanted {
    /// As the page wrote it.
    pub source: String,
    pub address: String,
    pub columns: usize,
    pub rows: usize,
}
pub struct Job {
    pub(super) key: Key,
    pub(super) wanted: Wanted,
    /// Missing when it may not be loaded.
    pub(super) source: Option<Source>,
}
pub enum Outcome {
    Ready(Frame),
    Failed,
    /// Its page was no longer in front; ask again.
    Later,
}
pub struct Delivery {
    pub key: Key,
    pub wanted: Wanted,
    pub outcome: Outcome,
}
type Deliver = Arc<dyn Fn(Delivery) + Send + Sync>;

#[derive(Default)]
struct Budget {
    bytes: usize,
    crashes: usize,
}

#[derive(Default)]
struct Shared {
    current: Key,
    cancelled: Arc<AtomicBool>,
    budgets: HashMap<Key, Budget>,
    kept: VecDeque<(Key, String, Arc<Vec<u8>>)>,
}
impl Shared {
    fn keep(&mut self, key: Key, address: &str, bytes: Arc<Vec<u8>>) {
        self.kept.push_back((key, address.to_owned(), bytes));
        while self.kept.iter().map(|(_, _, b)| b.len()).sum::<usize>() > KEPT_BYTES {
            self.kept.pop_front();
        }
    }
    fn kept(&self, key: Key, address: &str) -> Option<Arc<Vec<u8>>> {
        self.kept
            .iter()
            .find(|(k, a, _)| *k == key && a == address)
            .map(|(_, _, bytes)| bytes.clone())
    }
}
fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|error| error.into_inner())
}

pub struct Pictures {
    jobs: mpsc::SyncSender<Job>,
    deliver: Deliver,
    shared: Arc<Mutex<Shared>>,
}
impl Pictures {
    pub fn start(limits: Limits, deliver: Deliver) -> Result<Self> {
        let shared = Arc::<Mutex<Shared>>::default();
        let (jobs, queue) = mpsc::sync_channel::<Job>(MOST);
        let queue = Arc::new(Mutex::new(queue));
        let (loaded, arrived) = mpsc::sync_channel(THREADS);
        for _ in 0..THREADS {
            let (queue, shared, loaded) = (queue.clone(), shared.clone(), loaded.clone());
            std::thread::Builder::new()
                .name("metis-picture".into())
                .spawn(move || loop {
                    let job = queue.lock().unwrap_or_else(|e| e.into_inner()).recv();
                    let Ok(job) = job else { break };
                    let (key, wanted) = (job.key, job.wanted.clone());
                    // A panic in one download must not take the thread away from the others.
                    let bytes = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        load(job, &shared)
                    }))
                    .unwrap_or(Loaded::Failed);
                    if loaded.send((key, wanted, bytes)).is_err() {
                        break;
                    }
                })?;
        }
        let state = shared.clone();
        let decoded = deliver.clone();
        // The sandbox ends a worker together with the thread that started it.
        std::thread::Builder::new()
            .name("metis-pictures".into())
            .spawn(move || decode(&limits, &arrived, &state, &decoded))?;
        Ok(Self {
            jobs,
            shared,
            deliver,
        })
    }
    /// Work for a document no longer in front is dropped.
    pub fn focus(&self, key: Key) {
        let mut shared = lock(&self.shared);
        if shared.current != key {
            shared.cancelled.store(true, Ordering::Release);
            shared.cancelled = Arc::default();
            shared.current = key;
        }
    }
    pub fn forget(&self, tab: u64) {
        let mut shared = lock(&self.shared);
        if shared.current.0 == tab {
            shared.cancelled.store(true, Ordering::Release);
            shared.current = (0, 0);
        }
        shared.budgets.retain(|key, _| key.0 != tab);
        shared.kept.retain(|(key, ..)| key.0 != tab);
    }
    pub fn carry_document_budget(&self, key: Key) {
        let mut shared = lock(&self.shared);
        if let Some(old) = shared
            .budgets
            .keys()
            .copied()
            .find(|old| old.0 == key.0 && *old != key)
        {
            if let Some(budget) = shared.budgets.remove(&old) {
                shared.budgets.insert(key, budget);
            }
            for (cached, ..) in &mut shared.kept {
                if *cached == old {
                    *cached = key;
                }
            }
        }
    }

    pub fn load(&self, jobs: Vec<Job>) {
        for job in jobs {
            let key = job.key;
            let wanted = job.wanted.clone();
            if self.jobs.try_send(job).is_err() {
                (self.deliver)(Delivery {
                    key,
                    wanted,
                    outcome: Outcome::Failed,
                });
            }
        }
    }
}
enum Loaded {
    Bytes(Arc<Vec<u8>>),
    Failed,
    Later,
}
fn load(job: Job, shared: &Mutex<Shared>) -> Loaded {
    let reserve = match &job.source {
        Some(Source::Bytes(bytes)) => bytes.len(),
        // read_image may read one extra byte to detect an oversized stream.
        Some(Source::Fetch(_)) => metis_engine::media::MAX_ENCODED + 1,
        None => 0,
    };
    let cancelled = {
        let mut shared = lock(shared);
        if shared.current != job.key {
            return Loaded::Later;
        }
        if job.source.is_none() {
            return Loaded::Failed;
        }
        if let Some(bytes) = shared.kept(job.key, &job.wanted.address) {
            return Loaded::Bytes(bytes);
        }
        let budget = shared.budgets.entry(job.key).or_default();
        if budget.crashes >= CRASHES || reserve > DOCUMENT_BYTES.saturating_sub(budget.bytes) {
            return Loaded::Failed;
        }
        budget.bytes += reserve;
        shared.cancelled.clone()
    };
    let bytes = match job.source {
        None => unreachable!("missing source rejected at admission"),
        Some(Source::Bytes(bytes)) => bytes,
        Some(Source::Fetch(mut exchange)) => {
            exchange.cancel_on(cancelled.clone());
            match exchange.send().and_then(|answer| {
                read_image(answer.response.error_for_status()?, Some(cancelled.clone()))
            }) {
                Ok(bytes) => bytes,
                // A failed or cancelled transfer may already have read part of its body.
                // Keep the reservation charged when the byte count is unknown.
                Err(_) if cancelled.load(Ordering::Acquire) => return Loaded::Later,
                Err(_) => return Loaded::Failed,
            }
        }
    };
    let bytes = Arc::new(bytes);
    let mut shared = lock(shared);
    let Some(budget) = shared.budgets.get_mut(&job.key) else {
        return Loaded::Later;
    };
    budget.bytes -= reserve - bytes.len();
    if cancelled.load(Ordering::Acquire) {
        return Loaded::Later;
    }
    shared.keep(job.key, &job.wanted.address, bytes.clone());
    Loaded::Bytes(bytes)
}

fn decode(
    limits: &Limits,
    arrived: &mpsc::Receiver<(Key, Wanted, Loaded)>,
    shared: &Mutex<Shared>,
    deliver: &Deliver,
) {
    let mut worker: Option<Worker> = None;
    loop {
        let next = if worker.is_some() {
            arrived.recv_timeout(IDLE)
        } else {
            arrived
                .recv()
                .map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        let (key, wanted, loaded) = match next {
            Ok(next) => next,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                worker = None;
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let outcome = match loaded {
            Loaded::Failed => Outcome::Failed,
            Loaded::Later => Outcome::Later,
            Loaded::Bytes(_) if lock(shared).current != key => Outcome::Later,
            Loaded::Bytes(bytes) => match frame(&mut worker, limits, &bytes, &wanted) {
                Ok(frame) => Outcome::Ready(frame),
                Err(_) => {
                    if worker.as_ref().is_none_or(|worker| !worker.healthy()) {
                        worker = None;
                        let mut shared = lock(shared);
                        if shared.current == key {
                            if let Some(budget) = shared.budgets.get_mut(&key) {
                                budget.crashes += 1;
                            }
                        }
                    }
                    Outcome::Failed
                }
            },
        };
        deliver(Delivery {
            key,
            wanted,
            outcome,
        });
    }
}
fn frame(
    worker: &mut Option<Worker>,
    limits: &Limits,
    bytes: &[u8],
    wanted: &Wanted,
) -> Result<Frame> {
    let (width, height) = crate::graphics::canvas(wanted.columns, wanted.rows);
    let request = ImageRequest::new(bytes, width, height)?;
    if worker.is_none() {
        *worker = Some(Worker::spawn(limits)?);
    }
    worker
        .as_mut()
        .context("Picture decoder")?
        .request(Command::Image { request })?
        .frame
        .context("Image decoder returned no frame")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(key: Key, address: &str, source: Option<Source>) -> Job {
        Job {
            key,
            wanted: Wanted {
                source: address.into(),
                address: address.into(),
                columns: 4,
                rows: 2,
            },
            source,
        }
    }
    #[test]
    fn tab_switch_and_fragment_keep_the_document_budget() {
        let (jobs, _queue) = mpsc::sync_channel(MOST);
        let pictures = Pictures {
            jobs,
            shared: Arc::default(),
            deliver: Arc::new(|_| {}),
        };
        pictures.focus((1, 1));
        assert!(matches!(
            load(
                job((1, 1), "photo", Some(Source::Bytes(vec![0; 8]))),
                &pictures.shared
            ),
            Loaded::Bytes(_)
        ));
        let cancelled = lock(&pictures.shared).cancelled.clone();
        pictures.focus((2, 1));
        assert!(cancelled.load(Ordering::Acquire));
        pictures.focus((1, 1));
        pictures.carry_document_budget((1, 2));
        pictures.focus((1, 2));
        assert_eq!(lock(&pictures.shared).budgets[&(1, 2)].bytes, 8);
        assert!(lock(&pictures.shared).kept((1, 2), "photo").is_some());
        pictures.forget(1);
        assert!(lock(&pictures.shared).budgets.is_empty());
    }

    #[test]
    fn only_allowed_pictures_of_the_document_in_front_are_loaded_within_a_budget() {
        let shared = Mutex::new(Shared {
            current: (1, 1),
            ..Default::default()
        });
        let bytes = |n: usize| Some(Source::Bytes(vec![0; n]));
        assert!(matches!(
            load(job((2, 1), "a", bytes(5)), &shared),
            Loaded::Later
        ));
        assert!(matches!(
            load(job((1, 1), "a", None), &shared),
            Loaded::Failed
        ));
        assert!(matches!(
            load(job((1, 1), "a", bytes(5)), &shared),
            Loaded::Bytes(_)
        ));
        // The second size of the same picture comes from memory, for the same document only.
        assert!(matches!(
            load(job((1, 1), "a", bytes(5)), &shared),
            Loaded::Bytes(_)
        ));
        assert_eq!(lock(&shared).budgets[&(1, 1)].bytes, 5);
        assert!(lock(&shared).kept((1, 2), "a").is_none());
        for n in 0..8 {
            load(
                job((1, 1), &n.to_string(), bytes((DOCUMENT_BYTES - 5) / 8)),
                &shared,
            );
        }
        assert!(matches!(
            load(job((1, 1), "late", bytes(5)), &shared),
            Loaded::Failed
        ));
        assert_eq!(lock(&shared).budgets[&(1, 1)].bytes, DOCUMENT_BYTES - 3);
        let kept: usize = lock(&shared).kept.iter().map(|k| k.2.len()).sum();
        assert!(kept <= KEPT_BYTES);
    }
}
