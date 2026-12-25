//! Schedule document transfers separately from the single renderer. Each tab
//! owns at most one pending navigation. A background body waits for activation
//! so that completing it cannot evict the foreground page's live JS realm.
use super::{image_page, image_reply, image_reply_none, Page, Request, Response, Task};
use crate::network::{pictures::Pictures, Broker, Load, Outcome};
use anyhow::{bail, Context, Result};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc, Arc, Weak,
    },
};

/// Shared only by one navigation and its tab. A canceled transfer can finish
/// after a new navigation without advancing the new page's status.
#[derive(Clone)]
pub(super) struct Progress {
    started: std::time::Instant,
    phase: Arc<AtomicU8>,
    abandoned: Arc<AtomicBool>,
}
impl Progress {
    const QUEUED: u8 = 0;
    const FETCHING: u8 = 1;
    const WAITING: u8 = 2;
    const RENDERING: u8 = 3;
    const SCRIPTS: u8 = 4;

    pub(super) fn new() -> Self {
        Self {
            started: std::time::Instant::now(),
            phase: Arc::new(AtomicU8::new(Self::QUEUED)),
            abandoned: Default::default(),
        }
    }
    /// Its tab went elsewhere; the page's scripts need not run.
    pub(super) fn abandon(&self) {
        self.abandoned.store(true, Ordering::Release);
    }
    /// Downloaded and only waiting for its tab to be opened.
    pub(super) fn fetched(&self) -> bool {
        self.phase.load(Ordering::Relaxed) == Self::WAITING
    }
    pub(super) fn status(&self, spinner: &str) -> String {
        let label = match self.phase.load(Ordering::Relaxed) {
            Self::FETCHING => "Fetching page",
            Self::WAITING => "Waiting to render",
            Self::RENDERING => "Rendering page",
            Self::SCRIPTS => "Running page scripts",
            _ => "Queued",
        };
        let seconds = self.started.elapsed().as_secs();
        format!("Loading… {spinner}  {label} · {seconds}s")
    }
}

type Sender = mpsc::SyncSender<Request>;
pub(super) fn start(
    broker: Broker,
    limits: crate::limits::Limits,
    downloads: crate::downloads::Handle,
) -> Result<(Arc<Sender>, mpsc::Receiver<Response>)> {
    let (tx, rx) = mpsc::sync_channel(8);
    let tx = Arc::new(tx);
    let (results, responses) = mpsc::sync_channel(8);
    let sender = Arc::downgrade(&tx);
    let deliveries = results.clone();
    let pictures = Pictures::start(
        limits,
        Arc::new(move |delivery| {
            let _ = deliveries.send(Response::picture(delivery));
        }),
    )?;
    std::thread::Builder::new()
        .name("metis-broker".into())
        .spawn(move || run(broker, downloads, pictures, sender, rx, results))?;
    Ok((tx, responses))
}

// Includes abandoned transfers still waiting for blocking I/O to finish.
const MAX_TRANSFERS: usize = 8;
#[derive(Default)]
struct Transfers {
    running: usize,
    pending: HashMap<u64, (u64, Arc<AtomicBool>)>,
    waiting: HashMap<u64, Request>,
}
impl Transfers {
    fn cancel(&mut self, tab: u64) {
        self.waiting.remove(&tab);
        if let Some((_, cancel)) = self.pending.remove(&tab) {
            cancel.store(true, Ordering::Release);
        }
    }
    fn dispatch(
        &mut self,
        request: &Request,
        progress: Progress,
        sender: Weak<Sender>,
        fetch: impl FnOnce(Arc<AtomicBool>) -> Result<crate::network::Document> + Send + 'static,
    ) -> Result<()> {
        if self.running >= MAX_TRANSFERS {
            bail!("Too many document transfers; retry shortly");
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let (reader, pictures) = (request.reader, request.pictures);
        let (id, generation, width, height, javascript) = (
            request.id,
            request.generation,
            request.width,
            request.height,
            request.javascript,
        );
        std::thread::Builder::new()
            .name("metis-document".into())
            .spawn(move || {
                progress.phase.store(Progress::FETCHING, Ordering::Relaxed);
                let document =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fetch(flag)))
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("Document transfer failed")));
                progress.phase.store(Progress::WAITING, Ordering::Relaxed);
                if let Some(sender) = sender.upgrade() {
                    let _ = sender.send(Request {
                        task: Task::Loaded(Box::new(document), progress),
                        id,
                        generation,
                        width,
                        height,
                        javascript,
                        reader,
                        pictures,
                        url: String::new(),
                        after: None,
                        initiator: None,
                        submission: None,
                    });
                }
            })
            .context("Cannot start document transfer")?;
        self.running += 1;
        self.pending.insert(id, (generation, cancel));
        Ok(())
    }
}

fn run(
    mut broker: Broker,
    downloads: crate::downloads::Handle,
    pictures: Pictures,
    sender: Weak<Sender>,
    rx: mpsc::Receiver<Request>,
    results: mpsc::SyncSender<Response>,
) {
    let mut transfers = Transfers::default();
    let mut active = 1;
    while let Ok(mut r) = rx.recv() {
        let mut resumed = false;
        match r.task {
            Task::Activate { closed } => {
                // A closed foreground tab may share a worker with the one being restored.
                let wake = broker.resume_tab(r.id);
                if let Some(tab) = closed {
                    transfers.cancel(tab);
                    pictures.forget(tab);
                    broker.close(tab);
                }
                active = r.id;
                pictures.focus((r.id, r.generation));
                if let Some(ready) = transfers.waiting.remove(&active) {
                    r = ready;
                } else if let Some((_, width)) = wake.filter(|(g, _)| *g == r.generation) {
                    resumed = true;
                    r.task = Task::Worker(crate::protocol::Command::Tick { width, row: None });
                } else {
                    continue;
                }
            }
            Task::Loaded(..) => {
                transfers.running -= 1;
                if transfers
                    .pending
                    .get(&r.id)
                    .is_none_or(|(generation, _)| *generation != r.generation)
                {
                    continue;
                }
                transfers.pending.remove(&r.id);
                if active != r.id {
                    transfers.waiting.insert(r.id, r);
                    continue;
                }
            }
            _ => {}
        }
        broker.select((r.id, r.generation));
        broker.prefer_reader(r.reader);
        if let Task::Pictures(wanted) = r.task {
            pictures.load(broker.picture_jobs(wanted));
            continue;
        }
        if matches!(r.task, Task::Load(..) | Task::Loaded(..)) {
            broker.prefer_pictures(r.pictures);
        }
        let acknowledged = match &r.task {
            Task::Worker(crate::protocol::Command::Fields { fields, .. }) => fields.clone(),
            _ => Vec::new(),
        };
        let video_preview = matches!(&r.task, Task::PreviewVideo { .. });
        let preview = match &r.task {
            Task::PreviewImage { token } | Task::PreviewVideo { token } => Some(*token),
            Task::ResizeImage { preview } => *preview,
            _ => None,
        };
        let mut download = None;
        let mut video = None;
        let navigation = matches!(r.task, Task::Load(..) | Task::Loaded(..));
        let ticked = matches!(r.task, Task::Worker(crate::protocol::Command::Tick { .. }));
        let mut page_reply =
            |broker: &mut Broker, outcome: Outcome| -> Result<crate::protocol::Reply> {
                let mut image = None;
                let page = match outcome {
                    Outcome::Page(page) => Some(*page),
                    Outcome::Image { frame, url } => {
                        let page = image_page(&frame, url);
                        image = Some(frame);
                        Some(page)
                    }
                    Outcome::Video { clip, url } => {
                        let page = Page {
                            version: 1,
                            title: "Video preview".into(),
                            url,
                            lines: vec!["Video preview".into()],
                            ..Page::default()
                        };
                        video = Some(clip);
                        Some(page)
                    }
                    Outcome::Download(response) => {
                        download = Some(downloads.prepared(response)?);
                        None
                    }
                };
                Ok(crate::protocol::Reply {
                    id: 0,
                    navigation: None,
                    script_http: Vec::new(),
                    sockets: Vec::new(),
                    import_targets: Vec::new(),
                    commits: broker.take_commits(),
                    storage: Default::default(),
                    page,
                    frame: image,
                    prevented: false,
                    error: None,
                })
            };
        let result = match r.task {
            Task::Load(ref progress, traversal) => {
                transfers.cancel(r.id);
                match broker.begin_load(
                    &r.url,
                    r.width,
                    r.height,
                    r.initiator.as_deref(),
                    r.submission.take(),
                    traversal,
                ) {
                    Ok(Load::Fetch(transfer)) => {
                        pictures.forget(r.id);
                        if r.id == active {
                            pictures.focus((r.id, r.generation));
                        }
                        match transfers.dispatch(
                            &r,
                            progress.clone(),
                            sender.clone(),
                            move |cancel| transfer.run(Some(cancel)),
                        ) {
                            Ok(()) => continue,
                            Err(error) => Err(error),
                        }
                    }
                    Ok(Load::Fragment(page)) => {
                        let key = (r.id, r.generation);
                        pictures.carry_document_budget(key);
                        if r.id == active {
                            pictures.focus(key);
                        }
                        Ok(Outcome::Page(page))
                    }
                    Err(error) => Err(error),
                }
            }
            .and_then(|outcome| page_reply(&mut broker, outcome)),
            Task::Loaded(document, progress) => {
                progress.phase.store(Progress::RENDERING, Ordering::Relaxed);
                let (id, generation) = (r.id, r.generation);
                let mut show = |page: Page| {
                    progress.phase.store(Progress::SCRIPTS, Ordering::Relaxed);
                    // A reader that has gone is noticed when the finished page is sent.
                    let _ = results.send(Response::preview_of(id, generation, page));
                };
                let abandoned = || progress.abandoned.load(Ordering::Acquire);
                let early = crate::network::Early {
                    show: &mut show,
                    abandoned: &abandoned,
                };
                broker
                    .finish_load_early(*document, r.width, r.height, r.javascript, Some(early))
                    .and_then(|outcome| page_reply(&mut broker, outcome))
            }
            Task::Activate { .. } | Task::Pictures(_) => unreachable!("handled before dispatch"),
            Task::PreviewVideo { .. } => {
                broker.preview_video(&r.url, r.width, r.height).map(|clip| {
                    video = Some(clip);
                    image_reply_none()
                })
            }
            Task::PreviewImage { .. } => broker
                .preview_image(&r.url, r.width, r.height)
                .map(image_reply),
            Task::ResizeImage { .. } => broker.resize_image(r.width, r.height).map(image_reply),
            Task::Worker(command) => {
                // The selected link comes from the TUI before dispatching the
                // click. A script cannot supply a recovery destination in IPC.
                let link = match &r.after {
                    Some(super::After::Navigate(target, source)) if r.id == active => {
                        Some((target.as_str(), source.as_str()))
                    }
                    _ => None,
                };
                broker.command_for_link(command, link)
            }
        }
        .map_err(|e| format!("{e:#}"));
        if let Some(response) = broker.take_download() {
            download = downloads.prepared(response).ok();
        }
        let outgrown = (ticked || navigation)
            && broker.raise_outgrown(result.as_ref().ok().and_then(|reply| reply.page.as_ref()));
        if results
            .send(Response {
                provisional: false,
                resumed,
                picture: None,
                outgrown,
                challenge: broker.take_challenge().filter(|_| navigation),
                document_error: broker.document_error(),
                post_document: broker.is_post_document(),
                document_budget: broker.document_budget(),
                video_preview,
                video,
                download,
                preview,
                id: r.id,
                generation: r.generation,
                result,
                navigation,
                acknowledged,
                after: r.after,
            })
            .is_err()
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_transfer_cannot_advance_a_new_navigation() {
        let first = Progress::new();
        let worker = first.clone();
        let next = Progress::new();
        for (phase, expected) in [
            (Progress::FETCHING, "Fetching page"),
            (Progress::WAITING, "Waiting to render"),
            (Progress::RENDERING, "Rendering page"),
        ] {
            worker.phase.store(phase, Ordering::Relaxed);
            assert!(first.status("*").contains(expected));
            assert!(next.status("*").contains("Queued"));
        }
    }
}
