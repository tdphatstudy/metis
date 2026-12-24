//! Bounded background downloads. Bytes are saved as data, never executed.
use anyhow::{bail, Context, Result};
use reqwest::blocking::Response;
use rusqlite::{params, Connection};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};

const FILE_LIMIT: u64 = 100 * 1024 * 1024;
const PROFILE_LIMIT: u64 = 512 * 1024 * 1024;
const MAX_PENDING: usize = 4;
const MAX_HISTORY: usize = 200;
#[derive(Clone, Debug)]
pub struct Download {
    pub id: i64,
    pub url: String,
    pub name: String,
    pub state: String,
    pub received: u64,
    pub total: Option<u64>,
    pub path: String,
    pub error: String,
    cancel: Arc<AtomicBool>,
    revision: i64,
}
impl Download {
    pub fn active(&self) -> bool {
        matches!(self.state.as_str(), "Queued" | "Downloading" | "Cancelling")
    }
}
struct Shared {
    jobs: Vec<Download>,
    next_id: i64,
}
enum Source {
    Request {
        url: String,
        initiator: Option<String>,
        hint: Option<String>,
    },
    Prepared(Response),
}
struct Work {
    id: i64,
    source: Source,
}
#[derive(Clone)]
pub struct Handle {
    shared: Arc<Mutex<Shared>>,
    // Serializes restart with enqueue, including the initial SQLite write before
    // a queued download becomes visible in the list.
    restarting: Arc<Mutex<bool>>,
    queue: mpsc::SyncSender<Work>,
    database: PathBuf,
    directory: PathBuf,
}
pub struct Manager {
    pub handle: Handle,
}
impl Manager {
    pub fn new(
        profile: &Path,
        directory: PathBuf,
        cookies: Arc<crate::cookies::Jar>,
        logins: Arc<crate::network::auth::Credentials>,
    ) -> Result<Self> {
        let database = profile.join("browser.sqlite");
        fs::create_dir_all(&directory)?;
        let metadata = fs::symlink_metadata(&directory)?;
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            bail!("Download directory must be a real directory");
        }
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
        let db = connect(&database)?;
        initialize(&db)?;
        let mut jobs = {
            let mut statement=db.prepare("SELECT id,url,name,state,received,total,path,error,revision FROM downloads ORDER BY id DESC LIMIT 200")?;
            let rows = statement
                .query_map([], |r| {
                    Ok(Download {
                        id: r.get(0)?,
                        url: r.get(1)?,
                        name: r.get(2)?,
                        state: r.get(3)?,
                        received: u64::from(r.get::<_, u32>(4)?),
                        total: r.get::<_, Option<u32>>(5)?.map(u64::from),
                        path: r.get(6)?,
                        error: r.get(7)?,
                        revision: r.get(8)?,
                        cancel: Arc::new(AtomicBool::new(false)),
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows
        };
        for job in &mut jobs {
            if job.active() {
                job.state = "Interrupted".into();
                job.revision = job.revision.saturating_add(1);
                persist(&db, job)?;
            }
            // Never derive cleanup paths from a server filename or persisted path.
            let part = directory.join(format!(".metis-download-{}.part", job.id));
            if fs::symlink_metadata(&part).is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
            {
                let _ = fs::remove_file(part);
            }
        }
        let next_id = db.query_row("SELECT COALESCE(MAX(id),0)+1 FROM downloads", [], |r| {
            r.get(0)
        })?;
        let shared = Arc::new(Mutex::new(Shared { jobs, next_id }));
        let (queue, receiver) = mpsc::sync_channel::<Work>(MAX_PENDING);
        let handle = Handle {
            shared: shared.clone(),
            restarting: Arc::new(Mutex::new(false)),
            queue,
            database: database.clone(),
            directory: directory.clone(),
        };
        std::thread::Builder::new()
            .name("metis-downloads".into())
            .spawn(move || {
                let Ok(db) = connect(&database) else { return };
                while let Ok(work) = receiver.recv() {
                    let result = transfer(
                        &db,
                        &shared,
                        &directory,
                        (&cookies, &logins),
                        work.id,
                        work.source,
                    );
                    update(&db, &shared, work.id, |job| match result {
                        Ok(path) => {
                            job.state = "Completed".into();
                            job.path = path.to_string_lossy().into_owned();
                        }
                        Err(error) => {
                            job.state = if job.cancel.load(Ordering::Relaxed) {
                                "Cancelled"
                            } else {
                                "Failed"
                            }
                            .into();
                            job.error = crate::engine::safe_text(&format!("{error:#}"))
                                .replace(['\n', '\t'], " ")
                                .chars()
                                .take(512)
                                .collect();
                        }
                    });
                    // New download cookies persist with this profile, not another context.
                    let _ = cookies.persist(&db);
                }
            })?;
        Ok(Self { handle })
    }
}
impl Drop for Manager {
    fn drop(&mut self) {
        if let Ok(shared) = self.handle.shared.lock() {
            for job in &shared.jobs {
                if job.active() {
                    job.cancel.store(true, Ordering::Relaxed);
                }
            }
        }
    }
}
impl Handle {
    /// Only seal the queue when the caller is about to replace this process.
    pub fn begin_restart(&self) -> bool {
        let Ok(mut restarting) = self.restarting.try_lock() else {
            return false;
        };
        let Ok(shared) = self.shared.lock() else {
            return false;
        };
        if shared.jobs.iter().any(Download::active) {
            return false;
        }
        *restarting = true;
        true
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }
    pub fn snapshot(&self) -> Vec<Download> {
        self.shared
            .lock()
            .map(|s| s.jobs.clone())
            .unwrap_or_default()
    }
    pub fn start(&self, url: &str, initiator: Option<&str>) -> Result<i64> {
        self.named(url, initiator, None)
    }
    pub fn named(&self, url: &str, initiator: Option<&str>, hint: Option<&str>) -> Result<i64> {
        crate::network::http_url(&url::Url::parse(url)?)?;
        self.enqueue(
            url,
            Source::Request {
                url: url.into(),
                initiator: initiator.map(str::to_owned),
                hint: hint
                    .filter(|s| !s.is_empty())
                    .map(|s| s.chars().take(160).collect()),
            },
        )
    }
    pub fn prepared(&self, response: Response) -> Result<i64> {
        let url = response.url().to_string();
        self.enqueue(&url, Source::Prepared(response))
    }
    fn enqueue(&self, url: &str, source: Source) -> Result<i64> {
        let policy = crate::admin::policy();
        if policy.no_downloads {
            bail!("Downloads are turned off by administrator policy");
        }
        policy.check(&url::Url::parse(url)?)?;
        if url.len() > 8192 {
            bail!("Download URL is too long");
        }
        let restarting = self
            .restarting
            .lock()
            .map_err(|_| anyhow::anyhow!("Download state unavailable"))?;
        if *restarting {
            bail!("Metis is restarting");
        }
        let job = {
            let mut shared = self
                .shared
                .lock()
                .map_err(|_| anyhow::anyhow!("Download state unavailable"))?;
            if shared.jobs.iter().filter(|job| job.active()).count() >= MAX_PENDING {
                bail!("Download queue is full");
            }
            let id = shared.next_id;
            shared.next_id = shared
                .next_id
                .checked_add(1)
                .context("Download IDs exhausted")?;
            Download {
                id,
                url: url.into(),
                name: filename(None, url),
                state: "Queued".into(),
                received: 0,
                total: None,
                path: String::new(),
                error: String::new(),
                cancel: Arc::new(AtomicBool::new(false)),
                revision: 0,
            }
        };
        let db = connect(&self.database)?;
        persist(&db, &job)?;
        {
            let mut shared = self
                .shared
                .lock()
                .map_err(|_| anyhow::anyhow!("Download state unavailable"))?;
            shared.jobs.insert(0, job.clone());
            while shared.jobs.len() > MAX_HISTORY {
                if let Some(index) = shared.jobs.iter().rposition(|j| !j.active()) {
                    let old = shared.jobs.remove(index);
                    let _ = db.execute("DELETE FROM downloads WHERE id=?1", [old.id]);
                } else {
                    break;
                }
            }
        }
        if self.queue.try_send(Work { id: job.id, source }).is_err() {
            update(&db, &self.shared, job.id, |j| {
                j.state = "Failed".into();
                j.error = "Download queue unavailable".into();
            });
            bail!("Download queue unavailable");
        }
        Ok(job.id)
    }
    pub fn cancel(&self, id: i64) {
        let changed = if let Ok(mut shared) = self.shared.lock() {
            if let Some(job) = shared.jobs.iter_mut().find(|j| j.id == id && j.active()) {
                job.cancel.store(true, Ordering::Relaxed);
                job.state = if job.state == "Queued" {
                    "Cancelled"
                } else {
                    "Cancelling"
                }
                .into();
                job.revision = job.revision.saturating_add(1);
                Some(job.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(job) = changed {
            if let Ok(db) = connect(&self.database) {
                let _ = persist(&db, &job);
            }
        }
    }
}
fn connect(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(2))?;
    Ok(db)
}
fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS downloads(id INTEGER PRIMARY KEY,url TEXT NOT NULL,name TEXT NOT NULL,state TEXT NOT NULL,received INTEGER NOT NULL,total INTEGER,path TEXT NOT NULL,error TEXT NOT NULL,revision INTEGER NOT NULL DEFAULT 0)")?;
    let columns = db
        .prepare("PRAGMA table_info(downloads)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if !columns.iter().any(|name| name == "revision") {
        db.execute(
            "ALTER TABLE downloads ADD COLUMN revision INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    Ok(())
}
fn persist(db: &Connection, job: &Download) -> Result<()> {
    db.execute("INSERT INTO downloads(id,url,name,state,received,total,path,error,revision) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(id) DO UPDATE SET name=excluded.name,state=excluded.state,received=excluded.received,total=excluded.total,path=excluded.path,error=excluded.error,revision=excluded.revision WHERE excluded.revision>=downloads.revision",params![job.id,job.url,job.name,job.state,job.received as i64,job.total.map(|n|n as i64),job.path,job.error,job.revision])?;
    Ok(())
}
fn update(db: &Connection, shared: &Mutex<Shared>, id: i64, change: impl FnOnce(&mut Download)) {
    let job = shared.lock().ok().and_then(|mut shared| {
        let job = shared.jobs.iter_mut().find(|j| j.id == id)?;
        change(job);
        job.revision = job.revision.saturating_add(1);
        Some(job.clone())
    });
    if let Some(job) = job {
        let _ = persist(db, &job);
    }
}
fn transfer(
    db: &Connection,
    shared: &Mutex<Shared>,
    directory: &Path,
    (cookies, logins): (&crate::cookies::Jar, &crate::network::auth::Credentials),
    id: i64,
    source: Source,
) -> Result<PathBuf> {
    let cancel = shared
        .lock()
        .map_err(|_| anyhow::anyhow!("Download state unavailable"))?
        .jobs
        .iter()
        .find(|j| j.id == id)
        .context("Download missing")?
        .cancel
        .clone();
    if cancel.load(Ordering::Relaxed) {
        bail!("Cancelled");
    }
    let (response, hint) = match source {
        Source::Prepared(response) => (response, None),
        Source::Request {
            url,
            initiator,
            hint,
        } => {
            let jar = Arc::new(cookies.fork(initiator.as_deref(), true));
            let login = logins.get(&url::Url::parse(&url)?);
            let request = crate::network::http_client()
                .cookie_provider(jar)
                .timeout(Duration::from_secs(5))
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() >= 5
                        || crate::network::http_url(attempt.url()).is_err()
                    {
                        attempt.error("Download redirect rejected")
                    } else if let Err(error) = crate::admin::policy().check(attempt.url()) {
                        attempt.error(error.to_string())
                    } else {
                        attempt.follow()
                    }
                }))
                .build()?
                .get(url);
            // The client drops the login when a redirect leaves the host or port.
            let response = match login {
                Some(login) => request.basic_auth(login.user, Some(login.password)),
                None => request,
            }
            .send()?;
            (response, hint)
        }
    };
    let mut response = response.error_for_status()?;
    crate::network::http_url(response.url())?;
    let total = response.content_length();
    if total.is_some_and(|n| n > FILE_LIMIT) {
        bail!("Download exceeds 100 MiB file limit");
    }
    let name = filename_with_hint(
        response
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok()),
        response.url().as_str(),
        hint.as_deref(),
    );
    update(db, shared, id, |j| {
        j.name = name.clone();
        j.total = total;
        j.state = "Downloading".into();
    });
    let used = fs::read_dir(directory)?.take(4097).try_fold(
        (0u64, 0usize),
        |(sum, count), entry| -> Result<_> {
            let metadata = fs::symlink_metadata(entry?.path())?;
            Ok((
                sum.saturating_add(if metadata.is_file() {
                    metadata.len()
                } else {
                    0
                }),
                count + 1,
            ))
        },
    )?;
    if used.1 > 4096 || used.0 >= PROFILE_LIMIT {
        bail!("Download directory quota reached");
    }
    if fs2::available_space(directory)? < total.unwrap_or(1_048_576).saturating_add(8 * 1024 * 1024)
    {
        bail!("Not enough free disk space");
    }
    let part = directory.join(format!(".metis-download-{id}.part"));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&part)?;
    let _cleanup = PartialFile(part.clone());
    let started = Instant::now();
    let mut progress = Instant::now();
    let mut received = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("Cancelled");
        }
        if started.elapsed() > Duration::from_secs(600) {
            bail!("Download time limit exceeded");
        }
        let count = response.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        received += count as u64;
        if received > FILE_LIMIT || used.0.saturating_add(received) > PROFILE_LIMIT {
            bail!("Download size/directory quota exceeded");
        }
        file.write_all(&buffer[..count])?;
        if progress.elapsed() >= Duration::from_millis(100) {
            update(db, shared, id, |j| j.received = received);
            progress = Instant::now();
        }
    }
    if cancel.load(Ordering::Relaxed) {
        bail!("Cancelled");
    }
    if total.is_some_and(|n| n != received) {
        bail!("Download ended before the advertised length");
    }
    file.sync_all()?;
    drop(file);
    let mut destination = None;
    for number in 0..1000 {
        let candidate = directory.join(if number == 0 {
            name.clone()
        } else {
            format!("{number}-{name}")
        });
        match fs::hard_link(&part, &candidate) {
            Ok(()) => {
                destination = Some(candidate);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    let destination = destination.context("Cannot allocate a unique download filename")?;
    fs::remove_file(part)?;
    fs::File::open(directory)?.sync_all()?;
    update(db, shared, id, |j| j.received = received);
    Ok(destination)
}
struct PartialFile(PathBuf);
impl Drop for PartialFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn filename(header: Option<&str>, address: &str) -> String {
    filename_with_hint(header, address, None)
}
fn filename_with_hint(header: Option<&str>, address: &str, hint: Option<&str>) -> String {
    let mut regular = None;
    let mut extended = None;
    if let Some(header) = header {
        let mut quoted = false;
        let mut escaped = false;
        let mut start = 0;
        let mut parts = Vec::new();
        for (index, c) in header.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if c == '\\' && quoted {
                escaped = true;
                continue;
            }
            if c == '"' {
                quoted = !quoted;
            }
            if c == ';' && !quoted {
                parts.push(&header[start..index]);
                start = index + 1;
            }
        }
        parts.push(&header[start..]);
        for part in parts {
            let Some((name, value)) = part.trim().split_once('=') else {
                continue;
            };
            let value = value.trim().trim_matches('"');
            if name.eq_ignore_ascii_case("filename") && regular.is_none() {
                regular = Some(value.to_owned());
            }
            if name.eq_ignore_ascii_case("filename*") && extended.is_none() {
                if let Some((charset, rest)) = value.split_once('\'') {
                    if charset.eq_ignore_ascii_case("utf-8") {
                        extended = rest
                            .split_once('\'')
                            .and_then(|(_, value)| decode_filename(value));
                    }
                }
            }
        }
    }
    let name = extended
        .or(regular)
        .or_else(|| hint.filter(|s| !s.is_empty()).map(str::to_owned))
        .or_else(|| {
            let address = url::Url::parse(address).ok()?;
            let value = address.path_segments()?.next_back()?;
            decode_filename(value).or_else(|| Some(value.into()))
        })
        .unwrap_or_else(|| "download.bin".into());
    let base = name.rsplit(['/', '\\']).next().unwrap_or("download.bin");
    let mut result = String::new();
    for c in base.chars().take(256) {
        let c = if c.is_control()
            || matches!(c,'/'|'\\'|':'|'\0'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        {
            '_'
        } else {
            c
        };
        if result.len() + c.len_utf8() > 160 {
            break;
        }
        result.push(c);
    }
    let result = result.trim().trim_start_matches('.').trim().to_owned();
    if result.is_empty() {
        "download.bin".into()
    } else {
        result
    }
}
fn decode_filename(value: &str) -> Option<String> {
    if value.len() > 4096 {
        return None;
    }
    let bytes = value.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let a = char::from(*bytes.get(index + 1)?).to_digit(16)?;
            let b = char::from(*bytes.get(index + 2)?).to_digit(16)?;
            result.push((a * 16 + b) as u8);
            index += 3;
        } else {
            result.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(result).ok()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_excludes_concurrent_and_late_downloads() {
        let handle = Handle {
            shared: Arc::new(Mutex::new(Shared {
                jobs: vec![],
                next_id: 1,
            })),
            restarting: Arc::new(Mutex::new(false)),
            queue: mpsc::sync_channel(1).0,
            database: PathBuf::new(),
            directory: PathBuf::new(),
        };
        let broker = handle.clone();
        let enqueue = broker.restarting.lock().unwrap();
        assert!(!handle.begin_restart());
        drop(enqueue);
        assert!(handle.begin_restart());
        let error = broker.start("https://example.com/file", None).unwrap_err();
        assert!(error.to_string().contains("restarting"));
        assert!(handle.snapshot().is_empty());
    }

    #[test]
    fn stale_progress_or_cancel_writes_cannot_replace_terminal_state() {
        let db = Connection::open_in_memory().unwrap();
        initialize(&db).unwrap();
        let mut job = Download {
            id: 1,
            url: "https://example.com/file".into(),
            name: "file".into(),
            state: "Cancelled".into(),
            received: 42,
            total: None,
            path: String::new(),
            error: String::new(),
            cancel: Arc::new(AtomicBool::new(true)),
            revision: 2,
        };
        persist(&db, &job).unwrap();
        job.state = "Cancelling".into();
        job.revision = 1;
        persist(&db, &job).unwrap();
        assert_eq!(
            db.query_row("SELECT state FROM downloads WHERE id=1", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "Cancelled"
        );
    }
    #[test]
    fn server_names_cannot_choose_paths() {
        assert_eq!(filename(Some("attachment; filename=plain.txt; filename*=UTF-8''Ti%E1%BA%BFng%20Vi%E1%BB%87t.txt"),"https://example.com/x"),"Tiếng Việt.txt");
        assert_eq!(
            filename(
                Some("attachment; filename=\"report;2026.csv\""),
                "https://example.com/x"
            ),
            "report;2026.csv"
        );
        assert_eq!(
            filename(None, "https://example.com/caf%C3%A9.txt"),
            "café.txt"
        );
        assert_eq!(
            filename(
                Some("attachment; filename*=UTF-8''..%2F..%2Fevil.txt"),
                "https://example.com/x"
            ),
            "evil.txt"
        );
        assert_eq!(
            filename(
                Some("attachment; filename=\"../../.config/secrets\""),
                "https://example.com/x"
            ),
            "secrets"
        );
        assert_eq!(
            filename(
                Some("attachment; filename=\"..\\\\evil.txt\""),
                "https://example.com/x"
            ),
            "evil.txt"
        );
        assert_eq!(
            filename(Some("attachment; filename=\"..\""), "https://example.com/x"),
            "download.bin"
        );
        assert_eq!(
            filename(
                Some("attachment; filename=\"Tiếng Việt.txt\""),
                "https://example.com/x"
            ),
            "Tiếng Việt.txt"
        );
    }
}
