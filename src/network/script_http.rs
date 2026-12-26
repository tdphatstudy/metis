//! Requests made by page scripts. Admission happens on the broker's thread; the
//! transfer runs on its own, so a slow answer holds up neither the page nor the UI.
use super::{
    cors_grants, foreign_hop, http_url, needs_preflight, preflight_grants, private_network_blocked,
    request_base, resource_encoding, Broker, Exchange, ScriptPost,
};
use crate::protocol::{
    Redirects, ScriptHttpRequest, ScriptHttpResult, MODULE_LOADS_PER_DOCUMENT, SCRIPT_HTTP_IDS,
    SCRIPT_HTTP_RESPONSE_LIMIT, SCRIPT_LOAD_LIMIT,
};
use anyhow::{bail, Context, Result};
use reqwest::header::{self, HeaderName};
use std::{
    collections::VecDeque,
    io::Read as _,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

/// Transfers one document may have open at once, as browsers allow per host.
const MAX_RUNNING: usize = 8;
/// Transfer threads of all documents, counting those of pages that were left. A page
/// that keeps navigating waits for these instead of piling up more.
const MAX_THREADS: usize = 32;
/// Ceiling for one exchange. Pages may ask for less through XMLHttpRequest.timeout.
const TIMEOUT: Duration = Duration::from_secs(30);
/// How long a tick waits for answers it could hand to the page at once.
const DELIVERY_WAIT: Duration = Duration::from_millis(80);

/// A document can be rebuilt (a new realm) while its old requests are still running.
/// Their answers must not reach the new one, whose request ids start again.
pub(super) type Realm = (u64, u64);

pub(super) struct Transfers {
    realm: Realm,
    running: usize,
    waiting: VecDeque<ScriptHttpRequest>,
    /// Set when the document of the running transfers is gone.
    abandoned: Arc<AtomicBool>,
    /// One more reference per live transfer thread.
    threads: Arc<()>,
    /// Each answer with whether its script was refused for where it came from.
    sender: mpsc::Sender<(Realm, ScriptHttpResult, bool)>,
    finished: mpsc::Receiver<(Realm, ScriptHttpResult, bool)>,
    /// Dropped with the transfers, except that a paused page is told when it resumes.
    pub(super) sockets: super::sockets::Sockets,
}
impl Transfers {
    pub(super) fn idle(&self) -> bool {
        self.running == 0 && self.waiting.is_empty()
    }
    pub(super) fn abandon(&mut self) {
        self.abandoned.store(true, Ordering::Release);
        // Drop queued requests and already buffered bodies. Keep counting
        // abandoned threads until the OS returns from their blocking I/O.
        self.sockets.abandon();
        *self = Self {
            threads: self.threads.clone(),
            sockets: std::mem::take(&mut self.sockets),
            ..Self::default()
        };
    }
}
impl Default for Transfers {
    fn default() -> Self {
        let (sender, finished) = mpsc::channel();
        Self {
            realm: (0, 0),
            running: 0,
            waiting: VecDeque::new(),
            abandoned: Arc::default(),
            threads: Arc::default(),
            sender,
            finished,
            sockets: Default::default(),
        }
    }
}

/// A byte allowance shared by every transfer of a document.
#[derive(Clone)]
struct Allowance {
    spent: Arc<AtomicUsize>,
    total: usize,
}
impl Allowance {
    fn left(&self) -> usize {
        self.total
            .saturating_sub(self.spent.load(Ordering::Relaxed))
    }
    fn charge(&self, bytes: usize) -> Result<()> {
        if self.spent.fetch_add(bytes, Ordering::Relaxed) + bytes > self.total {
            bail!("Script HTTP response budget exceeded");
        }
        Ok(())
    }
}

/// An admitted request with everything its thread needs.
struct Job {
    request: ScriptHttpRequest,
    mode: crate::limits::ResourceMode,
    body: Option<Vec<u8>>,
    target: url::Url,
    origin: url::Origin,
    document: url::Url,
    client: reqwest::blocking::Client,
    jar: Option<Arc<crate::cookies::Jar>>,
    logins: Arc<super::auth::Credentials>,
    policy: crate::csp::Policy,
    cors: bool,
    /// Sent to another origin without asking it: its answer stays here.
    opaque: bool,
    embedding: bool,
    allowance: Allowance,
    abandoned: Arc<AtomicBool>,
}

const EMBEDDING_REFUSED: &str = "Script response did not grant cross-origin embedding";

/// Why a script request failed, when the reader should hear about it.
fn refused_embedding(result: &Result<ScriptHttpResult>) -> bool {
    result
        .as_ref()
        .is_err_and(|error| error.chain().any(|c| c.to_string() == EMBEDDING_REFUSED))
}

fn failed(id: u32, error: &anyhow::Error) -> ScriptHttpResult {
    ScriptHttpResult {
        id,
        timed_out: error.chain().any(|cause| {
            cause
                .downcast_ref::<reqwest::Error>()
                .is_some_and(reqwest::Error::is_timeout)
                || cause
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|err| err.kind() == std::io::ErrorKind::TimedOut)
        }),
        ..Default::default()
    }
}

impl Broker {
    pub(super) fn realm(&self) -> Realm {
        self.cache
            .get(&self.key)
            .map_or((0, 0), |cached| (cached.document, cached.script_realm))
    }
    /// Start what the page asked for, as far as the connection limit allows.
    pub(super) fn start_script_http(&mut self, requests: Vec<ScriptHttpRequest>) {
        let realm = self.realm();
        if self.transfers.realm != realm {
            self.transfers.abandon();
            self.transfers.realm = realm;
        }
        self.transfers.waiting.extend(requests);
        while self.transfers.running < MAX_RUNNING
            && Arc::strong_count(&self.transfers.threads) <= MAX_THREADS
        {
            let Some(request) = self.transfers.waiting.pop_front() else {
                break;
            };
            self.transfers.running += 1;
            let id = request.id;
            let label =
                crate::trace::enabled().then(|| format!("{} {}", request.method, request.target));
            let sender = self.transfers.sender.clone();
            let started = self.admit_script_http(request).and_then(|job| {
                let (sender, thread) = (sender.clone(), self.transfers.threads.clone());
                std::thread::Builder::new()
                    .name("metis-script-http".into())
                    .spawn(move || {
                        // Every request must be answered, or its page waits forever.
                        let mode = job.mode;
                        let asked = Instant::now();
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            job.run().and_then(|result| {
                                result.validate_for_mode(mode)?;
                                Ok(result)
                            })
                        }))
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("Script HTTP transfer failed")));
                        if let Some(label) = label {
                            crate::trace::line(|| {
                                let took = asked.elapsed().as_millis();
                                match &result {
                                    Ok(answer) => {
                                        // Binary-capable answers carry their body in Base64.
                                        let size = answer.bytes_base64.as_ref().map_or(
                                            answer.text.len(),
                                            |data| {
                                                let padding =
                                                    data.len() - data.trim_end_matches('=').len();
                                                (data.len() / 4 * 3).saturating_sub(padding)
                                            },
                                        );
                                        format!(
                                            "request {} {size} bytes in {took} ms {label}",
                                            answer.status
                                        )
                                    }
                                    Err(error) => {
                                        format!("request failed in {took} ms {label}: {error:#}")
                                    }
                                }
                            });
                        }
                        let refused = refused_embedding(&result);
                        let result = result.unwrap_or_else(|error| failed(id, &error));
                        let _ = sender.send((realm, result, refused));
                        drop(thread);
                    })
                    .context("Cannot start a script HTTP transfer")
            });
            if let Err(error) = started {
                crate::trace::line(|| format!("request {id} refused: {error:#}"));
                let _ = sender.send((realm, failed(id, &error), false));
            }
        }
    }
    /// Hand finished answers to the page, waiting briefly for running ones. A page
    /// that loads a chain of scripts advances through it here instead of one step per tick.
    pub(super) fn deliver_script_http(
        &mut self,
        reply: &mut crate::protocol::Reply,
        width: usize,
    ) -> Result<()> {
        let until = Instant::now() + DELIVERY_WAIT;
        // A page that moves the view is shown before a later one replaces it.
        while reply.navigation.is_none()
            && self.transfers.running > 0
            && !reply.page.as_ref().is_some_and(|page| page.focus.is_some())
        {
            let remaining = until.saturating_duration_since(Instant::now());
            let Ok((realm, result, refused)) = self.transfers.finished.recv_timeout(remaining)
            else {
                break;
            };
            if realm != self.transfers.realm || realm != self.realm() {
                continue;
            }
            self.transfers.running -= 1;
            if let Some(cached) = self.cache.get_mut(&self.key).filter(|_| refused) {
                let warning = super::diagnose::SCRIPT_REFUSED;
                if cached.warnings.len() < 100 && !cached.warnings.iter().any(|w| w == warning) {
                    cached.warnings.push(warning.into());
                }
            }
            let completed = self
                .worker_command(crate::protocol::Command::CompleteScriptHttp { result, width })?;
            self.start_script_http(completed.script_http);
            self.start_sockets(completed.sockets);
            super::replace_page(&mut reply.page, completed.page);
            reply.navigation = completed.navigation;
            if remaining.is_zero() {
                break;
            }
        }
        Ok(())
    }
    fn admit_script_http(&mut self, request: ScriptHttpRequest) -> Result<Job> {
        let cached = self
            .cache
            .get_mut(&self.key)
            .context("No active script document")?;
        let module_load = request.script.as_ref().is_some_and(|script| script.module);
        if !cached.request.javascript
            || (module_load && cached.module_requests >= MODULE_LOADS_PER_DOCUMENT)
            || (!module_load && cached.script_http_requests >= SCRIPT_HTTP_IDS as usize)
        {
            bail!("Script HTTP request limit");
        }
        if module_load {
            cached.module_requests += 1;
        } else {
            cached.script_http_requests += 1;
        }
        let body = request.validate_and_decode_body()?;
        let allowance = if request.script.is_some() || request.stylesheet.is_some() {
            // Script chunks are bounded by the document's script budget
            // rather than the smaller fetch/XHR allowance.
            Allowance {
                spent: cached.dynamic_script_bytes.clone(),
                total: cached
                    .request
                    .limits
                    .resource_bytes
                    .saturating_sub(cached.request.resource_size()),
            }
        } else {
            Allowance {
                spent: cached.script_http_bytes.clone(),
                total: 16 * SCRIPT_HTTP_RESPONSE_LIMIT,
            }
        };
        if allowance.left() == 0 {
            cached.outgrown |= request.script.is_some();
            bail!("Script HTTP response budget exceeded");
        }
        let document = url::Url::parse(&cached.url)?;
        let policy = crate::csp::Policy::new(&cached.url, &cached.request.csp);
        let base = request_base(
            &document,
            &policy,
            request.document_url.as_deref(),
            request.base.as_deref(),
        )?;
        let mut target = base.join(&request.target)?;
        target.set_fragment(None);
        let origin = document.origin();
        let data = target.scheme() == "data";
        let cross_origin = !data && target.origin() != origin;
        let credentials = !cross_origin && !request.omit_credentials;
        if data
            && (request.method != "GET" || request.script.is_some() || request.stylesheet.is_some())
        {
            bail!("Script data URL blocked");
        }
        if !data {
            http_url(&target)?;
            if crate::blocklist::blocked(&target, request.script.is_some() && !credentials) {
                bail!("Tracker request blocked");
            }
        }
        let embedding = cross_origin
            && request.script.as_ref().is_some_and(|script| {
                script.allow_embedding && script.integrity.is_none() && !request.allow_cors
            });
        // As for one written in the page, a stylesheet from another origin needs no grant
        // unless it asks to be checked.
        let linked = cross_origin
            && !request.allow_cors
            && request
                .stylesheet
                .as_ref()
                .is_some_and(|sheet| sheet.integrity.is_none());
        let admitted = match &request.script {
            Some(script) => {
                let (nonce, integrity) = (script.nonce.as_deref(), script.integrity.as_deref());
                if script.parser_inserted {
                    policy.resource_integrity(&target, true, nonce, integrity)
                } else {
                    policy.added_script(&target, nonce, integrity)
                }
            }
            None if request.media_probe => policy.media(&target),
            None => match &request.stylesheet {
                Some(sheet) => policy.resource_integrity(
                    &target,
                    false,
                    sheet.nonce.as_deref(),
                    sheet.integrity.as_deref(),
                ),
                None => policy.connect(&target),
            },
        };
        if !admitted
            || (cross_origin
                && ((!request.allow_cors && !request.no_cors && !embedding && !linked)
                    || (document.scheme() == "https" && target.scheme() != "https")
                    || private_network_blocked(&document, &target)))
        {
            bail!("Script HTTP target blocked");
        }
        // Without a grant the page may send only what a form could.
        if request.no_cors
            && request
                .headers
                .iter()
                .any(|(name, value)| name == "range" || needs_preflight(name, value))
        {
            bail!("Script HTTP header blocked");
        }
        if request.changes_state() {
            let fingerprint = ScriptPost {
                method: request.method.clone(),
                url: target.to_string(),
                headers: request.headers.clone(),
                body: body.clone(),
            };
            if !request.interactive
                && cached
                    .script_posts
                    .get(&fingerprint)
                    .is_some_and(|realm| *realm != cached.script_realm)
            {
                bail!("Script write already attempted before rebuilding the realm");
            }
            // Record the attempt before transmitting. A timeout cannot tell
            // us whether the remote endpoint committed the request.
            cached.script_posts.insert(fingerprint, cached.script_realm);
        }
        Ok(Job {
            client: self.clients.for_document(&document, credentials).clone(),
            jar: credentials.then(|| Arc::new(self.cookies.fork(Some(&cached.url), false))),
            logins: self.logins.clone(),
            opaque: cross_origin && request.no_cors,
            cors: cross_origin && !request.no_cors && !embedding && !linked,
            embedding,
            request,
            mode: cached.request.limits.mode,
            body,
            target,
            origin,
            document,
            policy,
            allowance,
            abandoned: self.transfers.abandoned.clone(),
        })
    }
}

impl Job {
    fn run(mut self) -> Result<ScriptHttpResult> {
        let loading_script = self.request.script.is_some();
        let loading_style = self.request.stylesheet.is_some();
        let limit = self
            .allowance
            .left()
            .min(if loading_script || loading_style {
                SCRIPT_LOAD_LIMIT
            } else if self.target.origin() == self.origin && !self.request.media_probe {
                crate::protocol::script_response_limit(self.mode)
            } else {
                SCRIPT_HTTP_RESPONSE_LIMIT
            });
        if self.target.scheme() == "data" {
            let mut consumed = 0;
            let result = script_data_response(&self.target, &self.request, limit, &mut consumed);
            self.allowance.charge(consumed)?;
            return result;
        }
        let timeout = match self.request.timeout_ms {
            0 => TIMEOUT,
            value => TIMEOUT.min(Duration::from_millis(value.into())),
        };
        let deadline = Instant::now() + timeout;
        let target_origin = self.target.origin();
        let origin_text = self.origin.ascii_serialization();
        if self.cors {
            self.preflight(&origin_text, timeout)?;
        }
        let mut exchange = Exchange::new(
            &self.client,
            reqwest::Method::from_bytes(self.request.method.as_bytes())?,
            self.target.clone(),
            deadline.saturating_duration_since(Instant::now()),
        );
        exchange.cancel_on(self.abandoned.clone());
        for (name, value) in &self.request.headers {
            exchange = exchange.header(HeaderName::from_bytes(name.as_bytes())?, value)?;
        }
        if self.cors || self.request.changes_state() {
            exchange = exchange.header(header::ORIGIN, &origin_text)?;
        }
        if let Some(body) = self.body.take() {
            if !self.request.body_is_base64 && !self.request.headers.contains_key("content-type") {
                exchange = exchange.header(header::CONTENT_TYPE, "text/plain;charset=UTF-8")?;
            }
            exchange = exchange.body(body);
        }
        if let Some(jar) = &self.jar {
            exchange = exchange.cookies(jar.clone()).logins(self.logins.clone());
        }
        let follows = target_origin == self.origin
            && !loading_script
            && !loading_style
            && !self.request.media_probe;
        let (policy, allowed) = (self.policy.clone(), self.origin.clone());
        let (redirects, moved) = (self.request.redirect, Arc::new(AtomicBool::new(false)));
        let noticed = moved.clone();
        // A script of another origin may be somewhere else than its address says.
        let foreign = self
            .request
            .script
            .as_ref()
            .filter(|_| self.embedding)
            .map(|script| {
                let (nonce, integrity) = (script.nonce.clone(), script.integrity.clone());
                (
                    self.document.clone(),
                    nonce,
                    integrity,
                    script.parser_inserted,
                )
            });
        let answer = exchange
            .follow(move |next| {
                noticed.store(true, Ordering::Release);
                if let Some((document, nonce, integrity, parser_inserted)) = &foreign {
                    foreign_hop(document, next)?;
                    let (nonce, integrity) = (nonce.as_deref(), integrity.as_deref());
                    let admitted = if *parser_inserted {
                        policy.resource_integrity(next, true, nonce, integrity)
                    } else {
                        policy.added_script(next, nonce, integrity)
                    };
                    if !admitted || redirects != Redirects::Follow {
                        bail!("Script HTTP redirect blocked");
                    }
                    return Ok(());
                }
                if !follows
                    || redirects != Redirects::Follow
                    || http_url(next).is_err()
                    || next.origin() != allowed
                    || !policy.connect(next)
                {
                    bail!("Script HTTP redirect blocked");
                }
                Ok(())
            })
            .send();
        // The page asked to be told of a redirect, not where it leads.
        if answer.is_err() && redirects == Redirects::Manual && moved.load(Ordering::Acquire) {
            return Ok(self.unread());
        }
        let answer = answer?;
        let (response, redirected) = (answer.response, answer.redirected);
        http_url(response.url())?;
        if !self.embedding && response.url().origin() != target_origin {
            bail!("Script HTTP response origin mismatch");
        }
        if self.opaque {
            return Ok(self.unread());
        }
        if self.cors
            && !cors_grants(
                response.headers(),
                &origin_text,
                self.request.include_credentials,
            )
        {
            bail!("CORS response denied");
        }
        if self.embedding
            && !super::transfer::resource_policy_allows(
                response.headers(),
                &self.document,
                response.url(),
            )
        {
            bail!(EMBEDDING_REFUSED);
        }
        if loading_style
            && !self.cors
            && !super::transfer::resource_policy_allows(
                response.headers(),
                &self.document,
                response.url(),
            )
        {
            bail!("Dynamic stylesheet response rejected");
        }
        let status = response.status();
        if self.request.media_probe {
            let mime = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.split(';').next())
                .map(|value| value.trim().to_ascii_lowercase())
                .unwrap_or_default();
            if !status.is_success()
                || !(mime.starts_with("audio/")
                    || mime.starts_with("video/")
                    || mime == "application/ogg")
            {
                bail!("Media response rejected");
            }
        }
        if self.request.script.is_some() {
            let mime = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.split(';').next())
                .unwrap_or("");
            if !status.is_success() || !super::transfer::javascript_mime(mime) {
                bail!("Dynamic script response rejected");
            }
        }
        if loading_style {
            let mime = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.split(';').next())
                .unwrap_or("")
                .trim();
            if !status.is_success() || !mime.eq_ignore_ascii_case("text/css") {
                bail!("Dynamic stylesheet response rejected");
            }
        }
        let url = response.url().to_string();
        let mut headers = std::collections::BTreeMap::<String, String>::new();
        for (name, value) in response.headers() {
            let name = name.as_str();
            if name.len() > 64 || matches!(name, "set-cookie" | "set-cookie2") {
                continue;
            }
            if self.cors
                && !matches!(
                    name,
                    "cache-control"
                        | "content-language"
                        | "content-length"
                        | "content-type"
                        | "expires"
                        | "last-modified"
                        | "pragma"
                )
                && !response
                    .headers()
                    .get_all(reqwest::header::ACCESS_CONTROL_EXPOSE_HEADERS)
                    .iter()
                    .filter_map(|value| value.to_str().ok())
                    .flat_map(|value| value.split(','))
                    .any(|header| {
                        (header.trim() == "*" && !self.request.include_credentials)
                            || header.trim().eq_ignore_ascii_case(name)
                    })
            {
                continue;
            }
            let Ok(value) = value.to_str() else { continue };
            if value.len() > 2048 {
                continue;
            }
            if let Some(previous) = headers.get_mut(name) {
                if previous.len() + value.len() + 2 <= 2048 {
                    previous.push_str(", ");
                    previous.push_str(value);
                }
            } else if headers.len() < 32 {
                headers.insert(name.to_owned(), value.to_owned());
            }
        }
        let bytes = self.read(response, limit)?;
        let (text, bytes_base64) = if self.request.binary {
            use base64::Engine as _;
            (
                String::new(),
                Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
            )
        } else {
            let encoding =
                resource_encoding(headers.get("content-type").map_or("", String::as_str));
            let (text, _, _) = encoding.decode(&bytes);
            self.allowance
                .charge(text.len().saturating_sub(bytes.len()))?;
            if text.len() > limit {
                bail!("Decoded resource exceeds byte limit");
            }
            (text.into_owned(), None)
        };
        let script = self.request.script.as_ref();
        let sheet = self.request.stylesheet.as_ref();
        if script
            .and_then(|script| script.integrity.as_deref())
            .or_else(|| sheet.and_then(|sheet| sheet.integrity.as_deref()))
            .is_some_and(|integrity| !crate::csp::integrity_matches(integrity, &text))
        {
            bail!("Dynamic resource integrity mismatch");
        }
        Ok(ScriptHttpResult {
            id: self.request.id,
            status: status.as_u16(),
            status_text: status.canonical_reason().unwrap_or_default().into(),
            url,
            headers,
            text,
            bytes_base64,
            timed_out: false,
            redirected,
            cors: self.cors,
            muted_script_errors: self.embedding,
            opaque: false,
        })
    }
    fn unread(&self) -> ScriptHttpResult {
        ScriptHttpResult {
            id: self.request.id,
            opaque: true,
            ..Default::default()
        }
    }
    /// Charge bytes as they arrive: transfers of one document share an allowance,
    /// and failed or truncated reads still spend it.
    fn read(&self, mut response: reqwest::blocking::Response, limit: usize) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        // An answer to HEAD names the encoding of a body that never comes.
        if self.request.method == "HEAD" {
            return Ok(bytes);
        }
        let mut chunk = [0u8; 16_384];
        loop {
            let n = response.read(&mut chunk)?;
            if n == 0 {
                return Ok(bytes);
            }
            if self.abandoned.load(Ordering::Relaxed) {
                bail!("The document of this request is gone");
            }
            self.allowance.charge(n)?;
            if bytes.len() + n > limit {
                bail!("Resource exceeds byte limit");
            }
            bytes.extend_from_slice(&chunk[..n]);
        }
    }
    fn preflight(&self, origin: &str, timeout: Duration) -> Result<()> {
        let requested = self
            .request
            .headers
            .iter()
            .filter(|(name, value)| needs_preflight(name, value))
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>();
        let explicit_method = !matches!(self.request.method.as_str(), "GET" | "HEAD" | "POST");
        if requested.is_empty() && !explicit_method {
            return Ok(());
        }
        let mut preflight = Exchange::new(
            &self.client,
            reqwest::Method::OPTIONS,
            self.target.clone(),
            timeout,
        )
        .header(header::ACCEPT, "*/*")?
        .header(header::ORIGIN, origin)?
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, &self.request.method)?;
        if !requested.is_empty() {
            preflight =
                preflight.header(header::ACCESS_CONTROL_REQUEST_HEADERS, &requested.join(","))?;
        }
        preflight.cancel_on(self.abandoned.clone());
        let answer = preflight.send()?.response;
        let allows_method = answer
            .headers()
            .get_all(header::ACCESS_CONTROL_ALLOW_METHODS)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(',').map(str::trim))
            .any(|method| {
                method == self.request.method
                    || (method == "*" && !self.request.include_credentials)
            });
        if !answer.status().is_success()
            || (explicit_method && !allows_method)
            || !preflight_grants(
                answer.headers(),
                origin,
                self.request.include_credentials,
                &requested,
            )
        {
            bail!("CORS preflight denied");
        }
        Ok(())
    }
}

fn script_data_response(
    target: &url::Url,
    request: &crate::protocol::ScriptHttpRequest,
    limit: usize,
    consumed: &mut usize,
) -> Result<crate::protocol::ScriptHttpResult> {
    use base64::Engine as _;
    let Some((metadata, encoded)) = target
        .as_str()
        .strip_prefix("data:")
        .and_then(|s| s.split_once(','))
    else {
        bail!("Invalid data URL");
    };
    let (metadata, is_base64) = match metadata.rsplit_once(';') {
        Some((mime, flag)) if flag.trim().eq_ignore_ascii_case("base64") => (mime.trim(), true),
        _ => (metadata.trim(), false),
    };
    let mime = if metadata.len() <= 1024 && reqwest::header::HeaderValue::from_str(metadata).is_ok()
    {
        if metadata.starts_with(';') {
            format!("text/plain{metadata}")
        } else if metadata.contains('/') {
            metadata.to_owned()
        } else {
            "text/plain;charset=US-ASCII".into()
        }
    } else {
        "text/plain;charset=US-ASCII".into()
    };
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut input = encoded.as_bytes();
    while let Some((&byte, rest)) = input.split_first() {
        if byte == b'%' && rest.len() >= 2 {
            let (high, low) = (
                char::from(rest[0]).to_digit(16),
                char::from(rest[1]).to_digit(16),
            );
            if let (Some(high), Some(low)) = (high, low) {
                bytes.push((high * 16 + low) as u8);
                input = &rest[2..];
                continue;
            }
        }
        bytes.push(byte);
        input = rest;
    }
    if is_base64 {
        bytes.retain(|byte| !byte.is_ascii_whitespace());
        let decoder = base64::engine::GeneralPurpose::new(
            &base64::alphabet::STANDARD,
            base64::engine::GeneralPurposeConfig::new()
                .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent)
                .with_decode_allow_trailing_bits(true),
        );
        bytes = decoder.decode(bytes)?;
    }
    *consumed = bytes.len().min(limit);
    if bytes.len() > limit {
        bail!("Data URL response exceeds byte limit");
    }
    let (text, bytes_base64) = if request.binary {
        (
            String::new(),
            Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
        )
    } else {
        let (text, _, _) = resource_encoding(&mime).decode(&bytes);
        *consumed = (*consumed).max(text.len().min(limit));
        if text.len() > limit {
            bail!("Decoded data URL response exceeds byte limit");
        }
        (text.into_owned(), None)
    };
    Ok(crate::protocol::ScriptHttpResult {
        id: request.id,
        status: 200,
        status_text: "OK".into(),
        url: target.to_string(),
        headers: [("content-type".into(), mime)].into(),
        text,
        bytes_base64,
        ..Default::default()
    })
}
