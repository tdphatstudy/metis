//! Network broker: workers never receive sockets or cookie/database access.
pub(crate) mod diagnose;
mod document;
pub(crate) mod upload;
pub use document::{Document, Load};
pub(crate) mod auth;
#[cfg(test)]
mod dispatch_tests;
mod exchange;
mod guard;
mod history;
mod images;
mod imports;
mod navigation;
#[cfg(test)]
mod navigation_tests;
pub mod pictures;
#[cfg(test)]
mod private_tests;
mod recovery;
mod render;
mod script_http;
pub(crate) mod site_data;
mod sockets;
mod subresources;
mod transfer;
use crate::{engine::Page, protocol::RenderRequest};
use anyhow::{bail, Context, Result};
use exchange::Exchange;
use rusqlite::{Connection, OptionalExtension};
use std::io::Read;
use std::{path::Path, sync::Arc};
use transfer::{
    cors_grants, cors_grants_origin, guarded, needs_preflight, preflight_grants, read_active,
    read_document, read_image, read_video, resource_encoding, transport_failure, Body, STALL,
};
pub(crate) fn http_client() -> reqwest::blocking::ClientBuilder {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::ACCEPT_LANGUAGE,
        reqwest::header::HeaderValue::from_static(metis_engine::environment::ACCEPT_LANGUAGE),
    );
    reqwest::blocking::Client::builder()
        .user_agent(metis_engine::environment::USER_AGENT)
        .default_headers(headers)
}
pub(crate) fn http_url(url: &url::Url) -> Result<()> {
    if url.as_str().len() > 8192
        || !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        bail!("Only HTTP(S) URLs without embedded credentials are supported");
    }
    Ok(())
}

/// History can advance between creation and delivery. A worker may name an
/// earlier route on this origin, but it cannot change the security principal
/// or authorize a base. The caller still validates the final destination.
fn request_base(
    document: &url::Url,
    policy: &crate::csp::Policy,
    captured: Option<&str>,
    candidate: Option<&str>,
) -> Result<url::Url> {
    let fallback = match captured {
        Some(address) => {
            let route = url::Url::parse(address)?;
            http_url(&route)?;
            if route.origin() != document.origin() {
                bail!("Request document origin mismatch");
            }
            route
        }
        None => document.clone(),
    };
    Ok(candidate
        .and_then(|value| fallback.join(value).ok())
        .filter(|url| http_url(url).is_ok() && policy.base(url))
        .unwrap_or(fallback))
}

/// A page on the public internet must not reach the reader's own machine or network through
/// its scripts or subresources: loopback, private, link-local and similar addresses, and
/// names that only exist locally. A page that is itself on such an address may reach its
/// neighbours, which is how local development servers work. This is the first check. The guarded
/// client's resolver also drops private addresses when opening a connection.
pub(crate) fn private_network_blocked(document: &url::Url, target: &url::Url) -> bool {
    !is_private_host(document) && is_private_host(target)
}

pub(crate) use guard::is_private_host;

impl<R: Read> Read for Body<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self
            .cancelled
            .as_ref()
            .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Acquire))
        {
            return Err(std::io::ErrorKind::ConnectionAborted.into());
        }
        self.reader.read(buffer)
    }
}

#[derive(Clone)]
pub struct Submission {
    pub upload_field: Option<String>,
    pub file: Option<upload::File>,
    pub source: String,
    pub method: String,
    pub fields: Vec<(String, String)>,
}
#[derive(Clone, PartialOrd, Ord, PartialEq, Eq)]
struct ScriptPost {
    method: String,
    url: String,
    headers: std::collections::BTreeMap<String, String>,
    body: Option<Vec<u8>>,
}
#[derive(Clone)]
struct Cached {
    history: history::DocumentHistory,
    method: reqwest::Method,
    status: reqwest::StatusCode,
    challenge: Option<auth::Challenge>,
    request: RenderRequest,
    url: String,
    warnings: Vec<String>,
    script_http_requests: usize,
    module_requests: usize,
    script_http_bytes: Arc<std::sync::atomic::AtomicUsize>,
    dynamic_script_bytes: Arc<std::sync::atomic::AtomicUsize>,
    /// Tells documents apart when a tab or address is used again.
    document: u64,
    /// A script it asked for later did not fit the budget.
    outgrown: bool,
    script_realm: u64,
    script_posts: std::collections::BTreeMap<ScriptPost, u64>,
}
// HTTP response policies belong to the broker. Worker metadata may add
// restrictions, but may never remove policies the broker already received.
fn append_document_policies(known: &mut Vec<String>, additional: &[String]) -> Result<()> {
    for policy in additional {
        if policy.len() > 8192 || policy.chars().any(char::is_control) {
            bail!("Invalid document security policy");
        }
        if !known.contains(policy) {
            if known.len() >= 32 {
                bail!("Too many document security policies");
            }
            known.push(policy.clone());
        }
    }
    Ok(())
}
type CachedImage = (Arc<Vec<u8>>, String);
struct PausedTab {
    key: (u64, u64),
    writer: Option<(String, bool)>,
}
impl PausedTab {
    fn new(key: (u64, u64)) -> Self {
        Self { key, writer: None }
    }
}
pub struct Broker {
    cookies: Arc<crate::cookies::Jar>,
    db: Connection,
    active: Option<((u64, u64), crate::worker::Worker)>,
    /// Same order as the suspended documents in the single active worker.
    parked: Vec<PausedTab>,
    cache: std::collections::BTreeMap<(u64, u64), Cached>,
    key: (u64, u64),
    limits: crate::limits::Limits,
    images: std::collections::BTreeMap<(u64, u64), CachedImage>,
    navigation: Option<crate::protocol::NavigationRequest>,
    commits: Vec<crate::protocol::NavigationCommit>,
    download: Option<reqwest::blocking::Response>,
    site_data: site_data::SiteData,
    /// The document last told about its cookies, and what it was told.
    cookie_view: Option<((u64, u64), String)>,
    logins: Arc<auth::Credentials>,
    chains: std::collections::BTreeMap<u64, (usize, std::time::Instant)>,
    resource_cache: crate::resource_cache::Cache,
    clients: exchange::Clients,
    transfers: script_http::Transfers,
    recovery: Option<recovery::Route>,
    documents: u64,
    /// Reader view requested for the next document to be rendered.
    /// New documents leave room for their pictures.
    show_pictures: bool,
    reader_next: bool,
}
pub enum Outcome {
    Page(Box<Page>),
    Image {
        frame: metis_engine::media::Frame,
        url: String,
    },
    Video {
        clip: Arc<crate::video::Clip>,
        url: String,
    },
    Download(reqwest::blocking::Response),
}
impl Broker {
    pub fn cookies(&self) -> Arc<crate::cookies::Jar> {
        self.cookies.clone()
    }
    pub fn new(profile: &Path, limits: crate::limits::Limits) -> Result<Self> {
        let db = Connection::open(profile.join("browser.sqlite"))?;
        db.busy_timeout(std::time::Duration::from_secs(2))?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS cookie_store(id INTEGER PRIMARY KEY CHECK(id=1), data BLOB NOT NULL)")?;
        site_data::initialize(&db)?;
        let data: Option<Vec<u8>> = db
            .query_row("SELECT data FROM cookie_store WHERE id=1", [], |r| r.get(0))
            .optional()?;
        let store = if let Some(data) = data {
            if data.len() > crate::cookies::MAX_BYTES {
                bail!("Stored cookie data exceeds limit");
            }
            cookie_store::serde::json::load(&data[..])
                .map_err(|_| anyhow::anyhow!("Stored cookie data is invalid"))?
        } else {
            cookie_store::CookieStore::default()
        };
        if store.iter_unexpired().count() > crate::cookies::MAX_COOKIES {
            bail!("Stored cookie count exceeds quota");
        }
        Ok(Self {
            cookies: Arc::new(crate::cookies::Jar::new(store)),
            db,
            active: None,
            parked: Vec::new(),
            cache: Default::default(),
            key: (0, 0),
            limits,
            images: Default::default(),
            navigation: None,
            commits: Vec::new(),
            download: None,
            reader_next: false,
            show_pictures: false,
            site_data: Default::default(),
            cookie_view: None,
            logins: Default::default(),
            chains: Default::default(),
            resource_cache: crate::resource_cache::Cache::open(profile),
            clients: exchange::Clients::new()?,
            transfers: Default::default(),
            recovery: None,
            documents: 0,
        })
    }
    pub fn select(&mut self, key: (u64, u64)) {
        if self.key != key {
            self.recovery = None;
        }
        self.key = key;
    }
    /// Only the broker knows the HTTP response code of the selected document.
    /// Resource failures and page-provided messages cannot change it.
    /// Names and passwords the reader gave in this session, shared with the screens.
    pub fn logins(&self) -> Arc<auth::Credentials> {
        self.logins.clone()
    }
    /// The selected document is a server's request to sign in.
    pub fn take_challenge(&mut self) -> Option<auth::Challenge> {
        self.cache.get_mut(&self.key)?.challenge.take()
    }
    pub fn is_post_document(&self) -> Option<bool> {
        Some(self.cache.get(&self.key)?.method == reqwest::Method::POST)
    }
    pub fn document_budget(&self) -> Option<(crate::limits::ResourceMode, usize)> {
        let limits = &self.cache.get(&self.key)?.request.limits;
        Some((limits.mode, limits.resource_bytes))
    }
    pub fn document_error(&self) -> Option<reqwest::StatusCode> {
        let status = self.cache.get(&self.key)?.status;
        (status.is_client_error() || status.is_server_error()).then_some(status)
    }
    pub fn prefer_reader(&mut self, reader: bool) {
        self.reader_next = reader;
    }
    /// Switch clocks before dispatching another command. An unfinished transfer
    /// prevents keeping its VM and must never deliver to the other tab.
    /// Return the restored generation and width when storage listeners need a tick.
    pub fn resume_tab(&mut self, tab: u64) -> Option<(u64, usize)> {
        self.recovery = None;
        let resume = self.parked.iter().position(|other| other.key.0 == tab);
        let snapshot = resume.and_then(|slot| {
            let cached = self.cache.get(&self.parked[slot].key)?;
            if !crate::csp::Policy::new(&cached.url, &cached.request.csp).keeps_origin() {
                return None;
            }
            Some(
                self.site_data
                    .load(&self.db, self.cookies.generation(), tab, &cached.url),
            )
        });
        let (key, worker) = self.active.as_mut()?;
        if let Some(slot) = resume {
            let other = self.parked[slot].key;
            let Some(snapshot) = snapshot else {
                self.suspend();
                return None;
            };
            let (source, cleared) = self.parked[slot]
                .writer
                .take()
                .map_or((None, false), |(url, clear)| (Some(url), clear));
            let source = source.filter(|url| {
                site_data::origin(url).is_some_and(|origin| {
                    self.cache
                        .get(&other)
                        .and_then(|c| site_data::origin(&c.url))
                        == Some(origin)
                })
            });
            let notify = source.is_some();
            let keep_current = self.transfers.idle();
            self.transfers.abandon();
            if worker
                .request(crate::protocol::Command::RestoreParked {
                    slot,
                    keep_current,
                    source,
                    cleared,
                    local: snapshot.local,
                    databases: snapshot.databases,
                })
                .is_err()
            {
                self.suspend();
            } else {
                self.parked.remove(slot);
                if keep_current {
                    self.parked.push(PausedTab::new(*key));
                }
                *key = other;
                if notify {
                    return Some((other.1, self.cache.get(&other)?.request.width));
                }
            }
            return None;
        }
        let suspended = key.0 != tab;
        if (suspended && !self.transfers.idle())
            || worker
                .request(crate::protocol::Command::SetSuspended { suspended })
                .is_err()
        {
            self.suspend();
        }
        None
    }
    fn suspend(&mut self) {
        self.recovery = None;
        self.cookie_view = None;
        self.transfers.abandon();
        self.active = None;
        self.parked.clear();
    }
    pub fn close(&mut self, id: u64) {
        self.chains.remove(&id);
        self.cache.retain(|(tab, _), _| *tab != id);
        self.images.retain(|(tab, _), _| *tab != id);
        self.site_data.close_tab(id);
        if self.active.as_ref().is_some_and(|(key, _)| key.0 == id) {
            self.suspend();
        } else if let Some(slot) = self.parked.iter().position(|p| p.key.0 == id) {
            self.parked.remove(slot);
            if let Some((_, worker)) = &mut self.active {
                if worker
                    .request(crate::protocol::Command::ForgetParked { slot })
                    .is_err()
                {
                    self.suspend();
                }
            }
        }
    }
    pub fn take_commits(&mut self) -> Vec<crate::protocol::NavigationCommit> {
        std::mem::take(&mut self.commits)
    }
    pub fn take_download(&mut self) -> Option<reqwest::blocking::Response> {
        self.download.take()
    }
    pub fn command(&mut self, command: crate::protocol::Command) -> Result<crate::protocol::Reply> {
        self.command_for_link(command, None)
    }
    pub fn command_for_link(
        &mut self,
        command: crate::protocol::Command,
        link: Option<(&str, &str)>,
    ) -> Result<crate::protocol::Reply> {
        let tick = matches!(&command, crate::protocol::Command::Tick { .. });
        let click =
            matches!(&command, crate::protocol::Command::Event { kind, .. } if kind == "click");
        if !tick {
            self.recovery = None;
        }
        let (width, user) = match &command {
            crate::protocol::Command::Event { width, .. }
            | crate::protocol::Command::Edit { width, .. }
            | crate::protocol::Command::Fields { width, .. } => (*width, true),
            crate::protocol::Command::Tick { width, .. }
            | crate::protocol::Command::Reader { width, .. }
            | crate::protocol::Command::Resize { width, .. }
            | crate::protocol::Command::CommitLocation { width, .. } => (*width, false),
            _ => (80, false),
        };
        if user {
            self.chains
                .insert(self.key.0, (0, std::time::Instant::now()));
        }
        if let crate::protocol::Command::Resize { width, rows } = &command {
            if let Some(cached) = self.cache.get_mut(&self.key) {
                cached.request.width = *width;
                if let Some(rows) = rows {
                    cached.request.rows = (*rows).clamp(1, 240);
                }
            }
        }
        let mut reply = self.worker_command(command)?;
        self.start_script_http(std::mem::take(&mut reply.script_http));
        self.start_sockets(std::mem::take(&mut reply.sockets));
        if tick {
            self.deliver_script_http(&mut reply, width)?;
            self.deliver_sockets(&mut reply, width)?;
        }
        let height = self
            .cache
            .get(&self.key)
            .map_or(24, |page| page.request.rows.saturating_sub(1));
        let reply = self.follow_navigation(reply, width, height)?;
        self.recover_route(reply, click.then_some(link).flatten(), width, height)
    }
    fn worker_command(
        &mut self,
        command: crate::protocol::Command,
    ) -> Result<crate::protocol::Reply> {
        let cached = self
            .cache
            .get(&self.key)
            .context("Document is no longer cached; reload the page")?;
        let address = cached.url.clone();
        let csp = cached.request.csp.clone();
        let resumed = self.active.as_ref().is_none_or(|(key, _)| *key != self.key);
        if resumed {
            let mut request = cached.request.clone();
            self.suspend();
            request.storage = self.stored_data(&address, &csp);
            let mut worker = crate::worker::Worker::spawn(&request.limits)?;
            let started = worker.render_reply(&request)?;
            self.record_storage(&address, &csp, &started.storage);
            self.active = Some((self.key, worker));
        }
        if self
            .cache
            .get(&self.key)
            .is_some_and(|cached| cached.request.javascript)
        {
            if let Err(error) = self.refresh_cookies(&address, &csp) {
                self.suspend();
                return Err(error);
            }
        }
        let toggled = match &command {
            crate::protocol::Command::Reader { enabled, .. } => Some(*enabled),
            _ => None,
        };
        let result = self
            .active
            .as_mut()
            .context("No active worker")?
            .1
            .request(command);
        if self
            .active
            .as_ref()
            .is_some_and(|(_, worker)| !worker.healthy())
        {
            self.suspend();
        }
        let mut reply = result?;
        let unsaved = self.record_storage(&address, &csp, &std::mem::take(&mut reply.storage));
        let cached = self
            .cache
            .get(&self.key)
            .context("Document is no longer cached; reload the page")?;
        if let Some(page) = &mut reply.page {
            page.warnings.extend(unsaved);
            page.url = cached.url.clone();
            page.warnings.extend(cached.warnings.iter().cloned());
            page.validate()?;
            if let Some(current) = self.cache.get_mut(&self.key) {
                if let Some(enabled) = toggled {
                    current.request.reader = enabled && page.reader;
                }
                for policy in &page.policies {
                    if !current.request.csp.contains(policy) {
                        if current.request.csp.len() >= 32 {
                            bail!("Too many document security policies");
                        }
                        current.request.csp.push(policy.clone());
                    }
                }
            }
        }
        if resumed {
            let current = self
                .cache
                .get_mut(&self.key)
                .context("Document is no longer cached")?;
            current.history = history::DocumentHistory::default();
            current.script_realm = current.script_realm.saturating_add(1);
        }
        Ok(reply)
    }
    /// Failing to save cookies must not take away the page that set them.
    fn save_cookies(&self, page: Option<&mut Page>) {
        if let (Err(error), Some(page)) = (self.cookies.persist(&self.db), page) {
            page.warnings.push(format!(
                "Cookies were not saved and may be lost on exit: {}",
                crate::clean(&error.to_string())
            ));
        }
    }
}

/// Show the newer page of one turn. That scripts failed is reported once, so it is carried over.
fn replace_page(page: &mut Option<Page>, newer: Option<Page>) {
    if let Some(mut newer) = newer {
        newer.script_failed |= page.as_ref().is_some_and(|page| page.script_failed);
        *page = Some(newer);
    }
}

/// Where a script of another origin may come from, at first and after each redirect. The
/// page's content security policy is checked besides.
fn foreign_hop(document: &url::Url, next: &url::Url) -> Result<()> {
    if http_url(next).is_err()
        || (document.scheme() == "https" && next.scheme() != "https")
        || private_network_blocked(document, next)
        || crate::blocklist::blocked(next, true)
    {
        bail!("Cross-origin script target blocked");
    }
    crate::admin::policy().check(next)
}

fn same_origin_redirects(origin: &url::Origin) -> impl Fn(&url::Url) -> Result<()> + Send {
    let origin = origin.clone();
    move |next| {
        if http_url(next).is_err() || next.origin() != origin {
            bail!("Resource redirect blocked");
        }
        Ok(())
    }
}

type Fetched = Option<(Result<String>, usize)>;

/// Discard bodies that cannot be admitted even if all outstanding requests
/// cost zero. Recompute in admission order after each completion (at most 32).
/// Keep charges and failure diagnostics for the final ordered pass.
/// What a load hands to its reader before it has finished.
pub struct Early<'a> {
    /// A first rendering without scripts, to read while they download and run.
    pub show: &'a mut dyn FnMut(Page),
    /// The reader has gone elsewhere, so the scripts need not run.
    pub abandoned: &'a dyn Fn() -> bool,
}

fn bound_completed_downloads(outputs: &mut [Fetched], mut remaining: usize) {
    for (result, used) in outputs.iter_mut().flatten() {
        if *used > remaining && result.is_ok() {
            *result = Err(anyhow::anyhow!("Resource exceeds byte limit"));
        }
        remaining = remaining.saturating_sub(*used);
    }
}

/// Hard ceiling for one document's subresource downloads. Stalls are cut much
/// sooner by `guarded` (10 s without a byte); this only bounds links that keep
/// trickling data, and each finished resource is cached so a retry resumes.
const RESOURCE_CEILING: std::time::Duration = std::time::Duration::from_secs(120);
/// Start stylesheets first and preserve document order within each group.
fn dispatch_order(is_script: &[bool]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..is_script.len()).collect();
    order.sort_by_key(|&job| is_script[job]);
    order
}
