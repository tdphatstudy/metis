//! Network broker: workers never receive sockets or cookie/database access.
use crate::{engine::Page, protocol::RenderRequest};
use anyhow::{bail, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use std::io::Read;
use std::{path::Path, sync::Arc};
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
fn cors_grants_origin(headers: &reqwest::header::HeaderMap, origin: &str) -> bool {
    let mut values = headers
        .get_all(reqwest::header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .iter();
    let allowed = values.next().and_then(|value| value.to_str().ok());
    values.next().is_none() && allowed.is_some_and(|value| value == "*" || value == origin)
}
fn transport_failure(error: &anyhow::Error) -> Option<String> {
    let mut transport = false;
    let mut status = None;
    for cause in error.chain().take(16) {
        if let Some(error) = cause.downcast_ref::<reqwest::Error>() {
            transport = true;
            if error.is_timeout() {
                return Some("Request timed out".into());
            }
            status = status.or(error.status());
        }
        if let Some(error) = cause.downcast_ref::<std::io::Error>() {
            transport = true;
            if error.kind() == std::io::ErrorKind::TimedOut {
                return Some("Request timed out".into());
            }
        }
    }
    status
        .map(|status| format!("HTTP {}", status.as_u16()))
        .or_else(|| transport.then(|| "Request failed".into()))
}
fn read(response: reqwest::blocking::Response, limit: usize) -> Result<String> {
    let mut consumed = 0;
    read_counted(response, limit, &mut consumed)
}
fn read_counted(
    response: reqwest::blocking::Response,
    limit: usize,
    consumed: &mut usize,
) -> Result<String> {
    read_active(response, limit, consumed, None)
}
fn read_active(
    response: reqwest::blocking::Response,
    limit: usize,
    consumed: &mut usize,
    activity: Option<&Activity>,
) -> Result<String> {
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let encoding = resource_encoding(content_type);
    let bytes = read_active_bytes(response, limit, consumed, activity)?;
    let (decoded, _, _) = encoding.decode(&bytes);
    *consumed = (*consumed).max(decoded.len().min(limit));
    if decoded.len() > limit {
        bail!("Decoded resource exceeds byte limit");
    }
    // A borrowed result means the bytes were already valid UTF-8: take them over
    // instead of copying, so a large script is not held twice while it is read.
    if matches!(decoded, std::borrow::Cow::Borrowed(_)) {
        drop(decoded);
        if let Ok(text) = String::from_utf8(bytes) {
            return Ok(text);
        }
        bail!("Resource decoding failed");
    }
    Ok(decoded.into_owned())
}
fn resource_encoding(content_type: &str) -> &'static encoding_rs::Encoding {
    content_type
        .split(';')
        .find_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            name.eq_ignore_ascii_case("charset")
                .then(|| {
                    encoding_rs::Encoding::for_label(
                        value.trim().trim_matches(['\'', '"']).as_bytes(),
                    )
                })
                .flatten()
        })
        .unwrap_or(encoding_rs::UTF_8)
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
/// Marks that a transfer is making progress; a transfer that stays silent for
/// `STALL` is abandoned even though its own request ceiling is much longer.
#[derive(Clone)]
struct Activity {
    base: std::time::Instant,
    last: Arc<std::sync::atomic::AtomicU64>,
}
impl Activity {
    fn new() -> Self {
        Self {
            base: std::time::Instant::now(),
            last: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        }
    }
    fn touch(&self) {
        self.last.store(
            self.base.elapsed().as_millis() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    fn idle(&self) -> std::time::Duration {
        self.base
            .elapsed()
            .saturating_sub(std::time::Duration::from_millis(
                self.last.load(std::sync::atomic::Ordering::Relaxed),
            ))
    }
}
const STALL: std::time::Duration = std::time::Duration::from_secs(10);
/// Runs a blocking transfer step on its own thread and gives up when it goes
/// silent. The blocking HTTP client has no per-read timeout, so the abandoned
/// thread ends at the request's own ceiling instead of holding the document.
fn guarded<T: Send + 'static>(
    stall: std::time::Duration,
    job: impl FnOnce(&Activity) -> T + Send + 'static,
) -> Result<T> {
    let activity = Activity::new();
    let shared = activity.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(job(&shared));
    });
    loop {
        match receiver.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(value) => return Ok(value),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if activity.idle() > stall {
                    bail!("Request timed out");
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => bail!("Request failed"),
        }
    }
}
fn read_counted_bytes(
    response: reqwest::blocking::Response,
    limit: usize,
    consumed: &mut usize,
) -> Result<Vec<u8>> {
    read_active_bytes(response, limit, consumed, None)
}
fn read_active_bytes(
    response: reqwest::blocking::Response,
    limit: usize,
    consumed: &mut usize,
    activity: Option<&Activity>,
) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut taken = response.take((limit + 1) as u64);
    let result = match activity {
        None => taken.read_to_end(&mut bytes).map(|_| ()),
        Some(activity) => (|| {
            let mut chunk = [0u8; 65536];
            loop {
                let n = taken.read(&mut chunk)?;
                if n == 0 {
                    return Ok(());
                }
                bytes.extend_from_slice(&chunk[..n]);
                activity.touch();
            }
        })(),
    };
    // Failed and truncated reads still spend the document's byte budget.
    *consumed = bytes.len().min(limit);
    result?;
    if bytes.len() > limit {
        bail!("Resource exceeds byte limit");
    }
    Ok(bytes)
}
fn read_image(response: reqwest::blocking::Response) -> Result<Vec<u8>> {
    let limit = metis_engine::media::MAX_ENCODED;
    if response.content_length().is_some_and(|n| n > limit as u64) {
        bail!("Image exceeds 4 MiB encoded limit");
    }
    let mut bytes = Vec::new();
    response.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        bail!("Image exceeds 4 MiB encoded limit");
    }
    Ok(bytes)
}
fn read_video(response: reqwest::blocking::Response) -> Result<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|n| n > crate::video::MAX_ENCODED as u64)
    {
        bail!("Video exceeds 16 MiB preview limit");
    }
    let mut bytes = Vec::with_capacity(crate::video::MAX_ENCODED + 1);
    response
        .take((crate::video::MAX_ENCODED + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > crate::video::MAX_ENCODED {
        bail!("Video exceeds 16 MiB preview limit");
    }
    Ok(bytes)
}
#[derive(Clone)]
pub struct Submission {
    pub source: String,
    pub method: String,
    pub fields: Vec<(String, String)>,
}
#[derive(Clone, PartialOrd, Ord, PartialEq, Eq)]
struct ScriptPost {
    url: String,
    headers: std::collections::BTreeMap<String, String>,
    body: Option<String>,
}
#[derive(Clone)]
struct Cached {
    request: RenderRequest,
    url: String,
    warnings: Vec<String>,
    script_http_requests: usize,
    module_requests: usize,
    script_http_bytes: usize,
    dynamic_script_bytes: usize,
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
pub struct Broker {
    cookies: Arc<crate::cookies::Jar>,
    db: Connection,
    active: Option<((u64, u64), crate::worker::Worker)>,
    cache: std::collections::BTreeMap<(u64, u64), Cached>,
    key: (u64, u64),
    limits: crate::limits::Limits,
    images: std::collections::BTreeMap<(u64, u64), CachedImage>,
    navigation: Option<crate::protocol::NavigationRequest>,
    commits: Vec<crate::protocol::NavigationCommit>,
    download: Option<reqwest::blocking::Response>,
    chains: std::collections::BTreeMap<u64, (usize, std::time::Instant)>,
    resource_cache: crate::resource_cache::Cache,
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
        let data: Option<Vec<u8>> = db
            .query_row("SELECT data FROM cookie_store WHERE id=1", [], |r| r.get(0))
            .optional()?;
        let store = if let Some(data) = data {
            if data.len() > 1_000_000 {
                bail!("Stored cookie data exceeds limit");
            }
            cookie_store::serde::json::load(&data[..])
                .map_err(|_| anyhow::anyhow!("Stored cookie data is invalid"))?
        } else {
            cookie_store::CookieStore::default()
        };
        if store.iter_unexpired().count() > 512 {
            bail!("Stored cookie count exceeds quota");
        }
        Ok(Self {
            cookies: Arc::new(crate::cookies::Jar::new(store)),
            db,
            active: None,
            cache: Default::default(),
            key: (0, 0),
            limits,
            images: Default::default(),
            navigation: None,
            commits: Vec::new(),
            download: None,
            chains: Default::default(),
            resource_cache: crate::resource_cache::Cache::open(profile),
        })
    }
    pub fn select(&mut self, key: (u64, u64)) {
        self.key = key;
    }
    pub fn suspend(&mut self) {
        self.active = None;
    }
    pub fn close(&mut self, id: u64) {
        self.chains.remove(&id);
        self.cache.retain(|(tab, _), _| *tab != id);
        self.images.retain(|(tab, _), _| *tab != id);
        if self.active.as_ref().is_some_and(|(key, _)| key.0 == id) {
            self.active = None;
        }
    }
    pub fn take_commits(&mut self) -> Vec<crate::protocol::NavigationCommit> {
        std::mem::take(&mut self.commits)
    }
    pub fn take_download(&mut self) -> Option<reqwest::blocking::Response> {
        self.download.take()
    }
    pub fn command(&mut self, command: crate::protocol::Command) -> Result<crate::protocol::Reply> {
        let (width, user) = match &command {
            crate::protocol::Command::Event { width, .. }
            | crate::protocol::Command::Fields { width, .. } => (*width, true),
            crate::protocol::Command::Tick { width }
            | crate::protocol::Command::Resize { width }
            | crate::protocol::Command::CommitLocation { width, .. } => (*width, false),
            _ => (80, false),
        };
        if user {
            self.chains
                .insert(self.key.0, (0, std::time::Instant::now()));
        }
        let mut reply = self.worker_command(command)?;
        if let Some(request) = reply.script_http.take() {
            let result = self.script_http(request);
            let completed = self
                .worker_command(crate::protocol::Command::CompleteScriptHttp { result, width })?;
            reply.page = completed.page.or(reply.page);
            reply.navigation = completed.navigation.or(reply.navigation);
        }
        self.follow_navigation(reply, width, 24)
    }
    fn worker_command(
        &mut self,
        command: crate::protocol::Command,
    ) -> Result<crate::protocol::Reply> {
        let cached = self
            .cache
            .get(&self.key)
            .context("Document is no longer cached; reload the page")?;
        let resumed = self.active.as_ref().is_none_or(|(key, _)| *key != self.key);
        if resumed {
            self.active = None;
            let mut worker = crate::worker::Worker::spawn(&cached.request.limits)?;
            worker.render(cached.request.clone())?;
            self.active = Some((self.key, worker));
        }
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
            self.active = None;
        }
        let mut reply = result?;
        if let Some(page) = &mut reply.page {
            page.url = cached.url.clone();
            page.warnings.extend(cached.warnings.iter().cloned());
            page.validate()?;
            if let Some(current) = self.cache.get_mut(&self.key) {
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
            current.script_realm = current.script_realm.saturating_add(1);
        }
        Ok(reply)
    }
    fn script_http(
        &mut self,
        request: crate::protocol::ScriptHttpRequest,
    ) -> crate::protocol::ScriptHttpResult {
        use crate::protocol::{ScriptHttpResult, SCRIPT_HTTP_RESPONSE_LIMIT, SCRIPT_LOAD_LIMIT};
        use reqwest::header::{HeaderName, HeaderValue};
        let mut consumed = 0;
        let id = request.id;
        let loading_script = request.script.is_some();
        let media_probe = request.media_probe;
        let attempt = (|| -> Result<ScriptHttpResult> {
            let cached = self
                .cache
                .get_mut(&self.key)
                .context("No active script document")?;
            let module_load = request.script.as_ref().is_some_and(|script| script.module);
            if !cached.request.javascript
                || (module_load
                    && cached.module_requests >= crate::protocol::MODULE_LOADS_PER_DOCUMENT)
                || (!module_load && cached.script_http_requests >= 64)
            {
                bail!("Script HTTP request limit");
            }
            if module_load {
                cached.module_requests += 1;
            } else {
                cached.script_http_requests += 1;
            }
            request.validate()?;
            let mut remaining =
                (16 * SCRIPT_HTTP_RESPONSE_LIMIT).saturating_sub(cached.script_http_bytes);
            if loading_script {
                let initial = cached
                    .request
                    .resources
                    .values()
                    .map(String::len)
                    .sum::<usize>();
                let available = cached
                    .request
                    .limits
                    .resource_bytes
                    .saturating_sub(initial + cached.dynamic_script_bytes);
                // Script chunks are bounded by the document's script budget
                // rather than the smaller fetch/XHR allowance.
                remaining = available;
            }
            if remaining == 0 {
                bail!("Script HTTP response budget exceeded");
            }
            let document = url::Url::parse(&cached.url)?;
            let policy = crate::csp::Policy::new(&cached.url, &cached.request.csp);
            let base = request
                .base
                .as_ref()
                .and_then(|value| document.join(value).ok())
                .filter(|url| http_url(url).is_ok() && policy.base(url))
                .unwrap_or_else(|| document.clone());
            let mut target = base.join(&request.target)?;
            target.set_fragment(None);
            if target.scheme() == "data" {
                if request.method != "GET" || loading_script || !policy.connect(&target) {
                    bail!("Script data URL blocked");
                }
                return script_data_response(
                    &target,
                    &request,
                    remaining.min(SCRIPT_HTTP_RESPONSE_LIMIT),
                    &mut consumed,
                );
            }
            http_url(&target)?;
            if crate::blocklist::blocked(&target) {
                bail!("Tracker request blocked");
            }
            let origin = document.origin();
            let target_origin = target.origin();
            let cross_origin = target_origin != origin;
            let embedding = cross_origin
                && request.script.as_ref().is_some_and(|script| {
                    script.allow_embedding && script.integrity.is_none() && !request.allow_cors
                });
            let cors = cross_origin && !embedding;
            let admit = |url: &url::Url| match &request.script {
                Some(script) => policy.resource_integrity(
                    url,
                    true,
                    script.nonce.as_deref(),
                    script.integrity.as_deref(),
                ),
                None if media_probe => policy.media(url),
                None => policy.connect(url),
            };
            if !admit(&target)
                || (cross_origin
                    && ((!request.allow_cors && !embedding)
                        || !matches!(request.method.as_str(), "GET" | "HEAD")
                        || (document.scheme() == "https" && target.scheme() != "https")
                        || request.headers.iter().any(|(name, value)| {
                            value.len() > 128
                                || match name.as_str() {
                                    "range" => false,
                                    "accept" => {
                                        value.bytes().any(|byte| b"\"():<>?@[\\]{}".contains(&byte))
                                    }
                                    _ => true,
                                }
                        })))
            {
                bail!("Script HTTP target blocked");
            }
            let timeout = if request.timeout_ms == 0 {
                5000
            } else {
                request.timeout_ms.min(5000)
            };
            let allowed = origin.clone();
            let redirected = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let followed = redirected.clone();
            let mut client = http_client()
                .timeout(std::time::Duration::from_millis(timeout.into()))
                .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                    if cross_origin
                        || loading_script
                        || media_probe
                        || attempt.previous().len() >= 5
                        || http_url(attempt.url()).is_err()
                        || attempt.url().origin() != allowed
                        || !policy.connect(attempt.url())
                    {
                        attempt.error("Script HTTP redirect blocked")
                    } else {
                        followed.store(true, std::sync::atomic::Ordering::Relaxed);
                        attempt.follow()
                    }
                }));
            if !cross_origin && !request.omit_credentials {
                client =
                    client.cookie_provider(Arc::new(self.cookies.fork(Some(&cached.url), false)));
            }
            let client = client.build()?;
            let target_url = target.to_string();
            let mut outgoing = client.request(
                reqwest::Method::from_bytes(request.method.as_bytes())?,
                target,
            );
            for (name, value) in &request.headers {
                outgoing = outgoing.header(
                    HeaderName::from_bytes(name.as_bytes())?,
                    HeaderValue::from_str(value)?,
                );
            }
            if cors || request.method == "POST" {
                outgoing = outgoing.header(reqwest::header::ORIGIN, origin.ascii_serialization());
            }
            if request.method == "POST" {
                let fingerprint = ScriptPost {
                    url: target_url,
                    headers: request.headers.clone(),
                    body: request.body.clone(),
                };
                if !request.interactive
                    && cached
                        .script_posts
                        .get(&fingerprint)
                        .is_some_and(|realm| *realm != cached.script_realm)
                {
                    bail!("Script POST already attempted before rebuilding the realm");
                }
                // Record the attempt before transmitting. A timeout cannot tell
                // us whether the remote endpoint committed the request.
                cached.script_posts.insert(fingerprint, cached.script_realm);
            }
            if let Some(body) = request.body {
                if !request.headers.contains_key("content-type") {
                    outgoing =
                        outgoing.header(reqwest::header::CONTENT_TYPE, "text/plain;charset=UTF-8");
                }
                outgoing = outgoing.body(body);
            }
            let response = outgoing.send()?;
            http_url(response.url())?;
            if response.url().origin() != target_origin {
                bail!("Script HTTP response origin mismatch");
            }
            if cors && !cors_grants_origin(response.headers(), &origin.ascii_serialization()) {
                bail!("CORS response denied");
            }
            if embedding {
                let mut policy = response
                    .headers()
                    .get_all("cross-origin-resource-policy")
                    .iter();
                if !policy.next().is_some_and(|value| value == "cross-origin")
                    || policy.next().is_some()
                {
                    bail!("Script response did not grant cross-origin embedding");
                }
            }
            let status = response.status();
            if media_probe {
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
            if loading_script {
                let mime = response
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.split(';').next())
                    .unwrap_or("");
                if !status.is_success()
                    || !matches!(
                        mime,
                        "text/javascript"
                            | "application/javascript"
                            | "text/ecmascript"
                            | "application/ecmascript"
                    )
                {
                    bail!("Dynamic script response rejected");
                }
            }
            let url = response.url().to_string();
            let mut headers = std::collections::BTreeMap::<String, String>::new();
            for (name, value) in response.headers() {
                let name = name.as_str();
                if name.len() > 64 || matches!(name, "set-cookie" | "set-cookie2") {
                    continue;
                }
                if cors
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
                            header.trim() == "*" || header.trim().eq_ignore_ascii_case(name)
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
            let limit = remaining.min(if loading_script {
                SCRIPT_LOAD_LIMIT
            } else {
                SCRIPT_HTTP_RESPONSE_LIMIT
            });
            let (text, bytes_base64) = if request.binary {
                use base64::Engine as _;
                let bytes = read_counted_bytes(response, limit, &mut consumed)?;
                (
                    String::new(),
                    Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
                )
            } else {
                (read_counted(response, limit, &mut consumed)?, None)
            };
            if request
                .script
                .as_ref()
                .and_then(|script| script.integrity.as_deref())
                .is_some_and(|integrity| !crate::csp::integrity_matches(integrity, &text))
            {
                bail!("Dynamic script integrity mismatch");
            }
            Ok(ScriptHttpResult {
                id: request.id,
                status: status.as_u16(),
                status_text: status.canonical_reason().unwrap_or_default().into(),
                url,
                headers,
                text,
                bytes_base64,
                timed_out: false,
                redirected: redirected.load(std::sync::atomic::Ordering::Relaxed),
                cors,
                muted_script_errors: embedding,
            })
        })();
        if let Some(cached) = self.cache.get_mut(&self.key) {
            cached.script_http_bytes += consumed;
            if loading_script {
                cached.dynamic_script_bytes += consumed;
            }
        }
        let attempt = attempt.and_then(|result| {
            result.validate()?;
            Ok(result)
        });
        attempt.unwrap_or_else(|error| ScriptHttpResult {
            id,
            timed_out: error
                .downcast_ref::<reqwest::Error>()
                .is_some_and(reqwest::Error::is_timeout)
                || error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|err| err.kind() == std::io::ErrorKind::TimedOut),
            ..Default::default()
        })
    }
    fn navigation_target(
        cached: &Cached,
        request: &crate::protocol::NavigationRequest,
    ) -> Result<url::Url> {
        request.validate()?;
        let policy = crate::csp::Policy::new(&cached.url, &cached.request.csp);
        if !cached.request.javascript || !policy.script_navigation() {
            bail!("Script navigation blocked by document policy");
        }
        let document = url::Url::parse(&cached.url)?;
        let base = request
            .base
            .as_ref()
            .and_then(|value| document.join(value).ok())
            .filter(|url| http_url(url).is_ok() && policy.base(url))
            .unwrap_or_else(|| document.clone());
        let target = if request.kind == crate::protocol::NavigationKind::Reload {
            document
        } else {
            base.join(&request.target)?
        };
        http_url(&target)?;
        crate::protocol::LocationParts::new(target.as_str())?;
        Ok(target)
    }
    fn same_document(a: &str, b: &str) -> bool {
        let (Ok(mut a), Ok(mut b)) = (url::Url::parse(a), url::Url::parse(b)) else {
            return false;
        };
        a.set_fragment(None);
        b.set_fragment(None);
        a == b
    }
    fn follow_navigation(
        &mut self,
        mut reply: crate::protocol::Reply,
        width: usize,
        height: usize,
    ) -> Result<crate::protocol::Reply> {
        while let Some(navigation) = reply.navigation.take() {
            // Script requests suppress a link's default action even if admission fails.
            reply.prevented = true;
            let result = (|| -> Result<()> {
                let cached = self
                    .cache
                    .get(&self.key)
                    .context("Missing navigation document")?
                    .clone();
                let target = Self::navigation_target(&cached, &navigation)?;
                let chain = self
                    .chains
                    .entry(self.key.0)
                    .or_insert((0, std::time::Instant::now()));
                if chain.0 >= 9 || chain.1.elapsed() > std::time::Duration::from_secs(20) {
                    bail!("Automatic navigation limit exceeded");
                }
                chain.0 += 1;
                let same_document = navigation.kind != crate::protocol::NavigationKind::Reload
                    && Self::same_document(&cached.url, target.as_str());
                let next = if same_document {
                    let mut next =
                        self.worker_command(crate::protocol::Command::CommitLocation {
                            parts: Box::new(crate::protocol::LocationParts::new(target.as_str())?),
                            width,
                        })?;
                    let current = self
                        .cache
                        .get_mut(&self.key)
                        .context("Missing navigation document")?;
                    current.url = target.to_string();
                    current.request.base_url = target.to_string();
                    if let Some(page) = &mut next.page {
                        page.url = target.to_string();
                    }
                    next
                } else {
                    self.cookies.context(Some(&cached.url), true, true);
                    let outcome = self.load_page(
                        target.as_str(),
                        width,
                        height,
                        cached.request.javascript,
                        None,
                        true,
                    )?;
                    match outcome {
                        Outcome::Page(page) => crate::protocol::Reply {
                            id: 0,
                            page: Some(*page),
                            frame: None,
                            prevented: true,
                            error: None,
                            navigation: self.navigation.take(),
                            script_http: None,
                            commits: Vec::new(),
                        },
                        Outcome::Download(response) => {
                            if !crate::csp::Policy::new(&cached.url, &cached.request.csp).download()
                            {
                                bail!("Download blocked by sandbox policy");
                            }
                            self.download = Some(response);
                            return Ok(());
                        }
                        _ => bail!("Script navigation to media preview unsupported"),
                    }
                };
                self.commits.push(crate::protocol::NavigationCommit {
                    kind: navigation.kind,
                    url: next
                        .page
                        .as_ref()
                        .map(|page| page.url.clone())
                        .unwrap_or_else(|| target.to_string()),
                    same_document,
                });
                reply = next;
                Ok(())
            })();
            if let Err(error) = result {
                let warning = format!(
                    "Navigation blocked: {}",
                    if error.downcast_ref::<reqwest::Error>().is_some() {
                        "Request failed".into()
                    } else {
                        crate::clean(&error.to_string())
                    }
                );
                if let Some(cached) = self.cache.get_mut(&self.key) {
                    if !cached.warnings.contains(&warning) && cached.warnings.len() < 100 {
                        cached.warnings.push(warning.clone());
                    }
                }
                if let Some(page) = &mut reply.page {
                    page.warnings.push(warning);
                }
                break;
            }
            if self.download.is_some() {
                break;
            }
        }
        reply.prevented |= !self.commits.is_empty();
        reply.commits = self.take_commits();
        self.save_cookies()?;
        Ok(reply)
    }
    pub fn load(
        &mut self,
        address: &str,
        width: usize,
        height: usize,
        javascript: bool,
        initiator: Option<&str>,
        submission: Option<Submission>,
    ) -> Result<Outcome> {
        self.chains
            .insert(self.key.0, (0, std::time::Instant::now()));
        self.commits.clear();
        self.download = None;
        if submission.is_none() {
            if let Some(old_key) = self
                .cache
                .iter()
                .find(|((id, _), cached)| {
                    *id == self.key.0
                        && Self::same_document(&cached.url, address)
                        && cached.url != address
                })
                .map(|(k, _)| *k)
            {
                let parts = crate::protocol::LocationParts::new(address)?;
                if let Some(cached) = self.cache.remove(&old_key) {
                    self.cache.insert(self.key, cached);
                }
                if let Some((key, _)) = &mut self.active {
                    if *key == old_key {
                        *key = self.key;
                    }
                }
                let mut reply = self.worker_command(crate::protocol::Command::CommitLocation {
                    parts: Box::new(parts),
                    width,
                })?;
                if let Some(current) = self.cache.get_mut(&self.key) {
                    current.url = address.into();
                    current.request.base_url = address.into();
                }
                if let Some(page) = &mut reply.page {
                    page.url = address.into();
                }
                let reply = self.follow_navigation(reply, width, height)?;
                self.commits = reply.commits;
                return Ok(Outcome::Page(Box::new(
                    reply.page.context("Missing fragment page")?,
                )));
            }
        }
        self.cookies.context(
            initiator,
            true,
            submission.as_ref().is_none_or(|s| s.method == "GET"),
        );
        let downloads_allowed = initiator.is_none()
            || self
                .cache
                .iter()
                .filter(|((id, _), _)| *id == self.key.0)
                .all(|(_, cached)| {
                    crate::csp::Policy::new(&cached.request.base_url, &cached.request.csp)
                        .download()
                });
        let result = self
            .load_page(address, width, height, javascript, submission, false)
            .and_then(|outcome| {
                if matches!(&outcome, Outcome::Download(_)) && !downloads_allowed {
                    bail!("Downloads blocked by page sandbox policy");
                }
                Ok(outcome)
            });
        if matches!(&result, Ok(Outcome::Download(_))) {
            // A download does not replace the current document or its VM.
            if let Some(old_key) = self.images.keys().copied().find(|key| key.0 == self.key.0) {
                if let Some(image) = self.images.remove(&old_key) {
                    self.images.insert(self.key, image);
                }
            }
            let old_key = self.cache.keys().copied().find(|key| key.0 == self.key.0);
            if let Some(old_key) = old_key {
                if let Some(cached) = self.cache.remove(&old_key) {
                    self.cache.insert(self.key, cached);
                }
                if let Some((key, _)) = &mut self.active {
                    if *key == old_key {
                        *key = self.key;
                    }
                }
            }
        }
        let result = match result {
            Ok(Outcome::Page(page)) => {
                let reply = crate::protocol::Reply {
                    id: 0,
                    page: Some(*page),
                    frame: None,
                    prevented: false,
                    error: None,
                    navigation: self.navigation.take(),
                    script_http: None,
                    commits: Vec::new(),
                };
                let reply = self.follow_navigation(reply, width, height)?;
                self.commits = reply.commits;
                Ok(Outcome::Page(Box::new(
                    reply.page.context("Missing navigation page")?,
                )))
            }
            other => other,
        };
        self.save_cookies()?;
        result
    }
    fn save_cookies(&self) -> Result<()> {
        let store = self
            .cookies
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("Cookie store lock failed"))?;
        let mut data = Vec::new();
        cookie_store::serde::json::save(&store, &mut data)
            .map_err(|_| anyhow::anyhow!("Cannot serialize cookies"))?;
        if data.len() > 1_000_000 {
            bail!("Cookie storage quota exceeded");
        }
        self.db.execute("INSERT INTO cookie_store(id,data) VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET data=excluded.data",rusqlite::params![data]).context("Cannot save profile cookies")?;
        Ok(())
    }
    fn image_frame(
        &mut self,
        bytes: &[u8],
        columns: usize,
        rows: usize,
    ) -> Result<metis_engine::media::Frame> {
        let command = crate::protocol::Command::Image {
            request: metis_engine::media::ImageRequest::new(
                bytes,
                columns.clamp(1, 240) as u32,
                rows.clamp(1, 80) as u32,
            )?,
        };
        let reply = if self.cache.contains_key(&self.key) {
            self.command(command)?
        } else {
            self.active = None;
            crate::worker::Worker::spawn(&self.limits)?.request(command)?
        };
        reply.frame.context("Image decoder returned no frame")
    }
    fn remember_image(
        &mut self,
        bytes: Vec<u8>,
        url: String,
        columns: usize,
        rows: usize,
    ) -> Result<metis_engine::media::Frame> {
        let frame = self.image_frame(&bytes, columns, rows)?;
        self.images.retain(|(id, _), _| *id != self.key.0);
        self.images.insert(self.key, (Arc::new(bytes), url));
        while self.images.len() > 5 {
            self.images.pop_first();
        }
        Ok(frame)
    }
    pub fn resize_image(
        &mut self,
        columns: usize,
        rows: usize,
    ) -> Result<metis_engine::media::Frame> {
        let (bytes, _) = self
            .images
            .get(&self.key)
            .context("Image is no longer cached")?
            .clone();
        self.image_frame(&bytes, columns, rows)
    }
    pub fn preview_image(
        &mut self,
        address: &str,
        columns: usize,
        rows: usize,
    ) -> Result<metis_engine::media::Frame> {
        use base64::Engine;
        let target = url::Url::parse(address)?;
        let cached = self
            .cache
            .get(&self.key)
            .context("No current document for image preview")?;
        let policy = crate::csp::Policy::new(&cached.request.base_url, &cached.request.csp);
        if !policy.image(&target) {
            bail!("Image blocked by document policy");
        }
        let bytes = if target.scheme() == "data" {
            if address.len() > 131072 {
                bail!("Inline image exceeds byte limit");
            }
            let (header, data) = address.split_once(',').context("Invalid inline image")?;
            if !header.starts_with("data:image/") || !header.ends_with(";base64") {
                bail!("Unsupported inline image encoding");
            }
            base64::engine::general_purpose::STANDARD.decode(data)?
        } else {
            http_url(&target)?;
            let jar = Arc::new(self.cookies.fork(Some(&cached.url), false));
            let redirect_policy = policy.clone();
            let client = http_client()
                .cookie_provider(jar)
                .timeout(std::time::Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                    if attempt.previous().len() >= 5
                        || http_url(attempt.url()).is_err()
                        || !redirect_policy.image(attempt.url())
                    {
                        attempt.error("Image redirect blocked")
                    } else {
                        attempt.follow()
                    }
                }))
                .build()?;
            let result = client.get(target).send();
            self.save_cookies()?;
            read_image(result?.error_for_status()?)?
        };
        self.remember_image(bytes, address.into(), columns, rows)
    }
    pub fn preview_video(
        &mut self,
        address: &str,
        columns: usize,
        rows: usize,
    ) -> Result<Arc<crate::video::Clip>> {
        let target = url::Url::parse(address)?;
        http_url(&target)?;
        let cached = self
            .cache
            .get(&self.key)
            .context("No current document for video preview")?;
        let policy = crate::csp::Policy::new(&cached.request.base_url, &cached.request.csp);
        if !policy.media(&target) {
            bail!("Video blocked by document policy");
        }
        let redirects = policy.clone();
        let jar = Arc::new(self.cookies.fork(Some(&cached.url), false));
        let client = http_client()
            .cookie_provider(jar)
            .timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() >= 5
                    || http_url(attempt.url()).is_err()
                    || !redirects.media(attempt.url())
                {
                    attempt.error("Video redirect blocked")
                } else {
                    attempt.follow()
                }
            }))
            .build()?;
        let result = client.get(target).send();
        self.save_cookies()?;
        let response = result?.error_for_status()?;
        let mime = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("");
        if !mime.starts_with("video/")
            && !matches!(mime, "application/octet-stream" | "application/ogg" | "")
        {
            bail!("Resource is not a video");
        }
        let bytes = read_video(response)?;
        crate::video::decode(&bytes, columns, rows)
    }
    fn load_page(
        &mut self,
        address: &str,
        width: usize,
        height: usize,
        javascript: bool,
        submission: Option<Submission>,
        script_navigation: bool,
    ) -> Result<Outcome> {
        let mut url = url::Url::parse(address)?;
        http_url(&url)?;
        let form_origin = if let Some(form) = &submission {
            let source = url::Url::parse(&form.source)?;
            if let Some(cached) = self
                .cache
                .iter()
                .find(|((id, _), c)| *id == self.key.0 && c.url == source.as_str())
                .map(|(_, c)| c)
            {
                if !crate::csp::Policy::new(&cached.request.base_url, &cached.request.csp)
                    .form(&url)
                {
                    bail!("Form action blocked by CSP");
                }
            }
            if source.origin() != url.origin()
                || !matches!(form.method.as_str(), "GET" | "POST")
                || form.fields.len() > 256
                || form
                    .fields
                    .iter()
                    .map(|(k, v)| k.len() + v.len())
                    .sum::<usize>()
                    > 65_536
            {
                bail!("Form submission rejected by origin or size policy");
            }
            Some(source.origin())
        } else {
            None
        };
        // HTTP requests omit fragments, but the committed document URL retains
        // the initiating fragment (or an explicit redirect fragment).
        let fragment = Arc::new(std::sync::Mutex::new(url.fragment().map(str::to_owned)));
        let redirects_fragment = fragment.clone();
        let redirected = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let redirect_signal = redirected.clone();
        let timeout = self
            .chains
            .get(&self.key.0)
            .map(|(_, start)| std::time::Duration::from_secs(20).saturating_sub(start.elapsed()))
            .unwrap_or(std::time::Duration::from_secs(15))
            .min(std::time::Duration::from_secs(15));
        if timeout.is_zero() {
            bail!("Automatic navigation deadline exceeded");
        }
        let client = http_client()
            .cookie_provider(self.cookies.clone())
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                redirect_signal.store(true, std::sync::atomic::Ordering::Relaxed);
                if let Some(value) = attempt.url().fragment() {
                    if let Ok(mut fragment) = redirects_fragment.lock() {
                        *fragment = Some(value.to_owned());
                    }
                }
                if attempt.previous().len() >= 5 {
                    attempt.error("Redirect limit exceeded")
                } else if http_url(attempt.url()).is_err()
                    || form_origin
                        .as_ref()
                        .is_some_and(|origin| *origin != attempt.url().origin())
                {
                    attempt.error("Disallowed redirect")
                } else {
                    attempt.follow()
                }
            }))
            .build()?;
        let request = if let Some(form) = &submission {
            if form.method == "POST" {
                client
                    .post(url)
                    .header(
                        "Origin",
                        url::Url::parse(&form.source)?
                            .origin()
                            .ascii_serialization(),
                    )
                    .form(&form.fields)
            } else {
                url.set_query(None);
                url.query_pairs_mut().extend_pairs(&form.fields);
                client.get(url)
            }
        } else {
            client.get(url)
        };
        let navigation_start = std::time::Instant::now();
        let time_origin_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|duration| u64::try_from(duration.as_millis()).ok());
        let elapsed_ms = || navigation_start.elapsed().as_millis().min(120_000) as u32;
        let response = request.send()?;
        let response_start_ms = elapsed_ms();
        let status = response.status();
        if response
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.to_ascii_lowercase().starts_with("attachment"))
        {
            return Ok(Outcome::Download(response.error_for_status()?));
        }
        let mut final_url = response.url().clone();
        if let Ok(fragment) = fragment.lock() {
            final_url.set_fragment(fragment.as_deref());
        }
        http_url(&final_url)?;
        let headers: Vec<String> = response
            .headers()
            .get_all("content-security-policy")
            .iter()
            .map(|v| v.to_str().map(str::to_owned))
            .collect::<std::result::Result<_, _>>()?;
        if headers.len() > 16 || headers.iter().any(|s| s.len() > 8192) {
            bail!("Response security policy exceeds limits");
        }
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if script_navigation
            && (content_type.starts_with("image/")
                || content_type.starts_with("video/")
                || content_type.split(';').next() == Some("application/ogg"))
        {
            bail!("Script navigation to media preview unsupported");
        }
        if content_type.starts_with("image/") {
            let bytes = read_image(response.error_for_status()?)?;
            self.active = None;
            let frame = self.remember_image(bytes, final_url.to_string(), width, height)?;
            self.cache.retain(|(id, _), _| *id != self.key.0);
            return Ok(Outcome::Image {
                frame,
                url: final_url.to_string(),
            });
        }
        if content_type.starts_with("video/")
            || content_type.split(';').next() == Some("application/ogg")
        {
            let bytes = read_video(response.error_for_status()?)?;
            self.active = None;
            let clip = crate::video::decode(&bytes, width, height)?;
            self.cache.retain(|(id, _), _| *id != self.key.0);
            self.images.retain(|(id, _), _| *id != self.key.0);
            return Ok(Outcome::Video {
                clip,
                url: final_url.to_string(),
            });
        }
        if !content_type.is_empty()
            && !content_type.starts_with("text/")
            && !content_type.starts_with("application/xhtml+xml")
        {
            return Ok(Outcome::Download(response.error_for_status()?));
        }
        let mime = content_type.split(';').next().unwrap_or("").trim();
        let is_html = matches!(mime, "text/html" | "application/xhtml+xml");
        let html = read(response, self.limits.page_bytes).with_context(|| {
            format!(
                "Document read failed ({} byte limit, {} mode)",
                self.limits.page_bytes, self.limits.mode
            )
        })?;
        let response_end_ms = elapsed_ms();
        let html = if is_html {
            html
        } else {
            format!(
                "<pre>{}</pre>",
                html.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            )
        };
        let mut request = RenderRequest {
            version: 1,
            html,
            width,
            javascript: false,
            resources: Default::default(),
            limits: self.limits.clone(),
            base_url: final_url.to_string(),
            csp: headers.clone(),
            navigation_timing: None,
        };
        // MIME admission and the bounded document read above preserve the old
        // realm for rejected targets, attachments and failed network reads.
        // Once a replacement document is admitted, reap its worker before the
        // discovery pass so the broker never owns two live renderer processes.
        self.active = None;
        let mut page = crate::render_request(RenderRequest {
            version: 1,
            html: request.html.clone(),
            width,
            javascript: false,
            resources: Default::default(),
            limits: self.limits.clone(),
            base_url: final_url.to_string(),
            csp: headers.clone(),
            navigation_timing: None,
        })?;
        append_document_policies(&mut request.csp, &page.policies)?;
        let policy = crate::csp::Policy::new(final_url.as_str(), &request.csp);
        let resource_base = url::Url::parse(&page.base_url)?;
        let resource_base = if policy.base(&resource_base) {
            resource_base
        } else {
            final_url.clone()
        };
        self.cookies.context(Some(final_url.as_str()), false, true);
        let allowed_origin = final_url.origin();
        let resource_client = http_client()
            .cookie_provider(self.cookies.clone())
            .connect_timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() >= 5
                    || http_url(attempt.url()).is_err()
                    || attempt.url().origin() != allowed_origin
                {
                    attempt.error("Resource redirect blocked")
                } else {
                    attempt.follow()
                }
            }))
            .build()?;
        let start = std::time::Instant::now();
        let mut total = 0;
        let mut warnings = Vec::new();
        if status.is_client_error() || status.is_server_error() {
            warnings.push(format!("HTTP {}", status.as_u16()));
        }
        let mut resources: Vec<_> = page
            .resources
            .iter()
            .take(self.limits.resource_count)
            .collect();
        let document_origin = final_url.origin().ascii_serialization();
        if javascript {
            // Under the shared byte ceiling, a large stylesheet must not starve
            // all classic scripts. This changes fetch priority only: the worker
            // still executes scripts and cascades styles in document order.
            resources.sort_by_key(|resource| !resource.script);
        }
        // Plan sequentially so policy decisions and warnings keep their order,
        // then download the admitted resources concurrently.
        enum Step {
            Warn(String),
            Fetch(usize),
        }
        let mut steps = Vec::new();
        let mut jobs: Vec<(usize, url::Url, bool)> = Vec::new();
        for (index, resource) in resources.iter().enumerate() {
            if resource.script && !javascript {
                continue;
            }
            let target = match resource_base.join(&resource.target) {
                Ok(u) => u,
                Err(_) => continue,
            };
            if !policy.resource_integrity(
                &target,
                resource.script,
                resource.nonce.as_deref(),
                resource.integrity.as_deref(),
            ) {
                steps.push(Step::Warn("Resource blocked by CSP".into()));
                continue;
            }
            let cross_origin = target.origin() != final_url.origin();
            if http_url(&target).is_err()
                || (cross_origin
                    && (resource.script
                        || resource.use_credentials
                        || (final_url.scheme() == "https" && target.scheme() != "https")))
            {
                let kind = if resource.script {
                    "script"
                } else {
                    "stylesheet"
                };
                steps.push(Step::Warn(format!("Cross-origin {kind} blocked")));
                continue;
            }
            if request.resources.contains_key(&resource.target) {
                continue;
            }
            steps.push(Step::Fetch(jobs.len()));
            jobs.push((index, target, cross_origin));
        }
        let anonymous_client = if jobs.iter().any(|job| job.2) {
            Some(
                http_client()
                    .connect_timeout(std::time::Duration::from_secs(10))
                    .redirect(reqwest::redirect::Policy::none())
                    .build()?,
            )
        } else {
            None
        };
        let resource_cache = &self.resource_cache;
        let resource_bytes = self.limits.resource_bytes;
        let limit_mode = self.limits.mode;
        let next_job = std::sync::atomic::AtomicUsize::new(0);
        // Stylesheets are small and block first paint; start them before scripts so
        // a multi-megabyte script cannot occupy every worker until the document
        // deadline expires. Results are still consumed in document order below.
        let dispatch = dispatch_order(
            &jobs
                .iter()
                .map(|job| resources[job.0].script)
                .collect::<Vec<_>>(),
        );
        type Fetched = Option<(Result<String>, usize)>;
        let outputs: std::sync::Mutex<Vec<Fetched>> =
            std::sync::Mutex::new((0..jobs.len()).map(|_| None).collect());
        std::thread::scope(|scope| {
            // Each download may buffer up to the whole budget, so bound the bytes
            // that can be in flight: six workers at the 2 MB standard budget, but
            // only two at the 24 MB expanded one.
            let workers = (48_000_000 / resource_bytes.max(1)).clamp(1, 6);
            for _ in 0..jobs.len().min(workers) {
                scope.spawn(|| loop {
                    let slot = next_job.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&index) = dispatch.get(slot) else {
                        break;
                    };
                    let (resource_index, target, cross_origin) = &jobs[index];
                    let resource = &resources[*resource_index];
                    let cross_origin = *cross_origin;
                    let mut consumed = 0;
                    let result = (|| -> Result<String> {
                        let remaining = RESOURCE_CEILING.saturating_sub(start.elapsed());
                        if remaining.is_zero() {
                            bail!("Document resource deadline exceeded");
                        }
                        let now = crate::resource_cache::unix_now();
                        let cache_key = target.as_str();
                        let looked_up = resource_cache.lookup(&document_origin, cache_key, now);
                        let check_mime = |mime: &str| -> Result<()> {
                            if resource.script
                                && !matches!(
                                    mime,
                                    "text/javascript"
                                        | "application/javascript"
                                        | "application/ecmascript"
                                        | "text/ecmascript"
                                )
                            {
                                bail!("Script MIME type blocked");
                            }
                            if !resource.script && mime != "text/css" {
                                bail!("Stylesheet MIME type blocked");
                            }
                            Ok(())
                        };
                        let check_integrity = |body: &str| -> Result<()> {
                            if resource
                                .integrity
                                .as_ref()
                                .is_some_and(|s| !crate::csp::integrity_matches(s, body))
                            {
                                bail!("Resource integrity mismatch");
                            }
                            Ok(())
                        };
                        let from_cache = |entry: &crate::resource_cache::Entry,
                                          consumed: &mut usize|
                         -> Result<String> {
                            check_mime(&entry.meta.mime)?;
                            *consumed = entry.body.len().min(resource_bytes);
                            if entry.body.len() > resource_bytes {
                                bail!("Resource exceeds byte limit");
                            }
                            check_integrity(&entry.body)?;
                            Ok(entry.body.clone())
                        };
                        let stale = match looked_up {
                            crate::resource_cache::Lookup::Fresh(entry) => {
                                if let Ok(body) = from_cache(&entry, &mut consumed) {
                                    return Ok(body);
                                }
                                consumed = 0;
                                None
                            }
                            crate::resource_cache::Lookup::Stale(entry) => Some(entry),
                            crate::resource_cache::Lookup::Miss => None,
                        };
                        let expected_origin = target.origin();
                        let outgoing = if cross_origin {
                            anonymous_client
                                .as_ref()
                                .expect("client initialized")
                                .get(target.clone())
                                .header(reqwest::header::ORIGIN, &document_origin)
                        } else {
                            resource_client.get(target.clone())
                        };
                        let outgoing = match &stale {
                            Some(entry) => {
                                let mut outgoing = outgoing;
                                if let Some(etag) = &entry.meta.etag {
                                    outgoing =
                                        outgoing.header(reqwest::header::IF_NONE_MATCH, etag);
                                }
                                if let Some(modified) = &entry.meta.last_modified {
                                    outgoing = outgoing
                                        .header(reqwest::header::IF_MODIFIED_SINCE, modified);
                                }
                                outgoing
                            }
                            None => outgoing,
                        };
                        let response = guarded(STALL, move |activity| {
                            activity.touch();
                            outgoing.timeout(remaining).send()
                        })??;
                        if let (Some(entry), reqwest::StatusCode::NOT_MODIFIED) =
                            (&stale, response.status())
                        {
                            if response.url().origin() == expected_origin {
                                let mut meta = crate::resource_cache::policy(
                                    response.headers(),
                                    crate::resource_cache::unix_now(),
                                )
                                .unwrap_or_else(|| entry.meta.clone());
                                meta.mime = entry.meta.mime.clone();
                                meta.etag = meta.etag.or_else(|| entry.meta.etag.clone());
                                meta.last_modified = meta
                                    .last_modified
                                    .or_else(|| entry.meta.last_modified.clone());
                                if let Ok(body) = from_cache(entry, &mut consumed) {
                                    resource_cache.refresh(
                                        &document_origin,
                                        cache_key,
                                        &meta,
                                        &body,
                                    );
                                    return Ok(body);
                                }
                                consumed = 0;
                            }
                            bail!("Resource revalidation failed");
                        }
                        let response = response.error_for_status()?;
                        if response.url().origin() != expected_origin {
                            bail!("Cross-origin resource redirect blocked");
                        }
                        if cross_origin {
                            if response.status().is_redirection() {
                                bail!("Cross-origin stylesheet redirect blocked");
                            }
                            if !cors_grants_origin(response.headers(), &document_origin) {
                                bail!("CORS stylesheet response denied");
                            }
                        }
                        let mime = response
                            .headers()
                            .get("content-type")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .split(';')
                            .next()
                            .unwrap_or("")
                            .trim();
                        check_mime(mime)?;
                        let store_meta = (response.status() == reqwest::StatusCode::OK)
                            .then(|| {
                                crate::resource_cache::policy(
                                    response.headers(),
                                    crate::resource_cache::unix_now(),
                                )
                            })
                            .flatten();
                        // Concurrent downloads cannot know the final shared total, so
                        // each may use the whole budget; the ordered pass below
                        // enforces the shared limit and keeps script priority.
                        let available = resource_bytes;
                        let (read, used) = guarded(STALL, move |activity| {
                            let mut used = 0;
                            let read = read_active(response, available, &mut used, Some(activity));
                            (read, used)
                        })?;
                        consumed = used;
                        let body = read?;
                        check_integrity(&body)?;
                        if let Some(meta) = store_meta {
                            resource_cache.store(&document_origin, cache_key, &meta, &body);
                        }
                        Ok(body)
                    })();
                    outputs.lock().expect("fetch results")[index] = Some((result, consumed));
                });
            }
        });
        let mut outputs = outputs.into_inner().expect("fetch results");
        for step in steps {
            let index = match step {
                Step::Warn(message) => {
                    warnings.push(message);
                    continue;
                }
                Step::Fetch(index) => index,
            };
            if start.elapsed() > RESOURCE_CEILING + std::time::Duration::from_secs(5)
                || total >= resource_bytes
            {
                warnings.push("Resource budget reached".into());
                break;
            }
            let resource = &resources[jobs[index].0];
            let (result, consumed) = outputs[index].take().expect("download finished");
            let remaining_budget = resource_bytes - total;
            total += consumed;
            let result = result
                .map_err(|error| {
                    let detail = error.to_string();
                    if matches!(
                        detail.as_str(),
                        "Resource exceeds byte limit" | "Decoded resource exceeds byte limit"
                    ) {
                        anyhow::anyhow!(
                            "{detail} (remaining: {remaining_budget} bytes; shared limit: {resource_bytes} bytes; mode: {limit_mode})"
                        )
                    } else {
                        error
                    }
                })
                .and_then(|body| {
                    if consumed > remaining_budget {
                        bail!(
                            "Resource exceeds byte limit (remaining: {remaining_budget} bytes; shared limit: {resource_bytes} bytes; mode: {limit_mode})"
                        )
                    }
                    Ok(body)
                });
            match result {
                Ok(body) => {
                    request.resources.insert(resource.target.clone(), body);
                }
                Err(error) => {
                    // reqwest errors may contain full URLs (including credentials
                    // or query tokens). Keep transport diagnostics independent of URLs.
                    let detail = if let Some(detail) = transport_failure(&error) {
                        detail
                    } else {
                        error
                            .to_string()
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(180)
                            .collect()
                    };
                    let kind = if resource.script {
                        "script"
                    } else {
                        "stylesheet"
                    };
                    warnings.push(format!("Subresource unavailable ({kind}): {detail}"));
                }
            }
        }
        {
            let mut budget = resource_bytes.saturating_sub(total);
            let sheets: Vec<(String, url::Url)> = page
                .resources
                .iter()
                .filter(|r| !r.script && request.resources.contains_key(&r.target))
                .filter_map(|r| Some((r.target.clone(), resource_base.join(&r.target).ok()?)))
                .collect();
            let mut fetcher = ImportFetcher {
                client: &resource_client,
                policy: &policy,
                cache: &self.resource_cache,
                partition: &document_origin,
                origin: final_url.origin(),
                started: start,
                budget: &mut budget,
                fetched: 0,
                warnings: &mut warnings,
            };
            for (target, base) in sheets {
                if let Some(css) = request.resources.get(&target) {
                    if let Some(expanded) = fetcher.expand(css, &base, 0) {
                        request.resources.insert(target, expanded);
                    }
                }
            }
        }
        request.javascript = javascript && is_html;
        let mut worker = crate::worker::Worker::spawn(&request.limits)?;
        if let Some(time_origin_ms) = time_origin_ms.filter(|_| {
            request.javascript && !redirected.load(std::sync::atomic::Ordering::Relaxed)
        }) {
            request.navigation_timing = Some(crate::protocol::NavigationTiming {
                time_origin_ms,
                response_start_ms,
                response_end_ms,
                script_start_ms: elapsed_ms(),
            });
        }
        let mut reply = worker.request(crate::protocol::Command::Render {
            request: request.clone(),
        })?;
        self.navigation = reply.navigation.take();
        page = reply.page.context("Missing rendered page")?;
        // Meta policies inserted by initial scripts must also constrain broker fetches.
        for policy in &page.policies {
            if !request.csp.contains(policy) {
                if request.csp.len() >= 32 {
                    bail!("Too many document security policies");
                }
                request.csp.push(policy.clone());
            }
        }
        self.active = Some((self.key, worker));
        self.cache.retain(|(id, _), _| *id != self.key.0);
        self.images.retain(|(id, _), _| *id != self.key.0);
        self.cache.insert(
            self.key,
            Cached {
                request,
                url: final_url.to_string(),
                warnings: warnings.clone(),
                script_http_requests: 0,
                module_requests: 0,
                script_http_bytes: 0,
                dynamic_script_bytes: 0,
                script_realm: 0,
                script_posts: Default::default(),
            },
        );
        while self.cache.len() > 5 {
            self.cache.pop_first();
        }
        page.warnings.extend(warnings);
        page.url = final_url.into();
        page.validate()?;
        Ok(Outcome::Page(Box::new(page)))
    }
}

/// Downloads `@import`ed stylesheets and splices them into their importer (see `css_import`).
/// Same-origin only; every import is bounded by depth, count, bytes and the document deadline.
struct ImportFetcher<'a> {
    client: &'a reqwest::blocking::Client,
    policy: &'a crate::csp::Policy,
    cache: &'a crate::resource_cache::Cache,
    partition: &'a str,
    origin: url::Origin,
    started: std::time::Instant,
    budget: &'a mut usize,
    fetched: usize,
    warnings: &'a mut Vec<String>,
}
impl ImportFetcher<'_> {
    const MAX_DEPTH: usize = 4;
    const MAX_IMPORTS: usize = 32;

    /// Returns the sheet with its imports resolved, or `None` when it has none.
    fn expand(&mut self, css: &str, base: &url::Url, depth: usize) -> Option<String> {
        let imports = crate::css_import::find(css);
        if imports.is_empty() {
            return None;
        }
        let mut bodies = std::collections::HashMap::new();
        for import in &imports {
            if bodies.contains_key(&import.target) {
                continue;
            }
            if depth >= Self::MAX_DEPTH || self.fetched >= Self::MAX_IMPORTS {
                break;
            }
            let Ok(target) = base.join(&import.target) else {
                continue;
            };
            let Some(body) = self.fetch(&target) else {
                continue;
            };
            let body = self.expand(&body, &target, depth + 1).unwrap_or(body);
            bodies.insert(import.target.clone(), body);
        }
        Some(crate::css_import::inline(css, &imports, &bodies))
    }

    fn fetch(&mut self, target: &url::Url) -> Option<String> {
        if target.origin() != self.origin || http_url(target).is_err() {
            self.warnings
                .push("Cross-origin stylesheet blocked".to_string());
            return None;
        }
        if !self.policy.resource_integrity(target, false, None, None) {
            self.warnings.push("Resource blocked by CSP".to_string());
            return None;
        }
        self.fetched += 1;
        let remaining = RESOURCE_CEILING.saturating_sub(self.started.elapsed());
        if remaining.is_zero() || *self.budget == 0 {
            return None;
        }
        let now = crate::resource_cache::unix_now();
        if let crate::resource_cache::Lookup::Fresh(entry) =
            self.cache.lookup(self.partition, target.as_str(), now)
        {
            if entry.meta.mime == "text/css" && entry.body.len() <= *self.budget {
                *self.budget -= entry.body.len();
                return Some(entry.body);
            }
        }
        let request = self.client.get(target.clone());
        let limit = *self.budget;
        let fetched = guarded(STALL, move |activity| -> Result<_> {
            activity.touch();
            let response = request.timeout(remaining).send()?.error_for_status()?;
            let mime = response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let meta = crate::resource_cache::policy(
                response.headers(),
                crate::resource_cache::unix_now(),
            );
            let mut used = 0;
            let body = read_active(response, limit, &mut used, Some(activity))?;
            Ok((mime, meta, body, used))
        })
        .ok()?;
        let (mime, meta, body, used) = match fetched {
            Ok(value) => value,
            Err(_) => {
                self.warnings
                    .push("Subresource unavailable (stylesheet): @import failed".to_string());
                return None;
            }
        };
        *self.budget = self.budget.saturating_sub(used);
        if mime != "text/css" {
            self.warnings
                .push("Subresource unavailable (stylesheet): @import type blocked".to_string());
            return None;
        }
        if let Some(meta) = meta {
            self.cache
                .store(self.partition, target.as_str(), &meta, &body);
        }
        Some(body)
    }
}

/// Download start order for planned subresources: stylesheets before scripts,
/// otherwise document order. `is_script[i]` describes job `i`.
/// Hard ceiling for one document's subresource downloads. Stalls are cut much
/// sooner by `guarded` (10 s without a byte); this only bounds links that keep
/// trickling data, and each finished resource is cached so a retry resumes.
const RESOURCE_CEILING: std::time::Duration = std::time::Duration::from_secs(120);
fn dispatch_order(is_script: &[bool]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..is_script.len()).collect();
    order.sort_by_key(|&job| is_script[job]);
    order
}

#[cfg(test)]
mod dispatch_tests {
    use super::dispatch_order;

    #[test]
    fn stylesheets_start_downloading_before_scripts_in_document_order() {
        assert_eq!(
            dispatch_order(&[true, true, false, true, false]),
            vec![2, 4, 0, 1, 3]
        );
        assert!(dispatch_order(&[]).is_empty());
        assert_eq!(dispatch_order(&[true, true]), vec![0, 1]);
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::*;
    use crate::protocol::{NavigationKind, NavigationRequest};
    fn cached() -> Cached {
        Cached {
            request: RenderRequest {
                version: 1,
                html: String::new(),
                width: 80,
                javascript: true,
                resources: Default::default(),
                base_url: "https://document.invalid/dir/page?old=1#start".into(),
                csp: vec![],
                navigation_timing: None,
                limits: Default::default(),
            },
            url: "https://document.invalid/dir/page?old=1#start".into(),
            warnings: vec![],
            script_http_requests: 0,
            module_requests: 0,
            script_http_bytes: 0,
            dynamic_script_bytes: 0,
            script_realm: 0,
            script_posts: Default::default(),
        }
    }
    fn request(target: &str, base: Option<&str>) -> NavigationRequest {
        NavigationRequest {
            kind: NavigationKind::Assign,
            target: target.into(),
            base: base.map(str::to_owned),
        }
    }
    #[test]
    fn navigation_resolves_request_time_base_but_reload_uses_document_url() {
        let mut page = cached();
        assert_eq!(
            Broker::navigation_target(&page, &request("next", Some("/captured/")))
                .unwrap()
                .as_str(),
            "https://document.invalid/captured/next"
        );
        page.request.csp = vec!["base-uri 'none'".into()];
        assert_eq!(
            Broker::navigation_target(&page, &request("next", Some("https://other.invalid/")))
                .unwrap()
                .as_str(),
            "https://document.invalid/dir/next"
        );
        assert_eq!(
            Broker::navigation_target(
                &page,
                &NavigationRequest {
                    kind: NavigationKind::Reload,
                    target: String::new(),
                    base: None
                }
            )
            .unwrap()
            .as_str(),
            page.url
        );
        assert!(Broker::same_document(
            &page.url,
            "https://document.invalid/dir/page?old=1#other"
        ));
        assert!(!Broker::same_document(
            &page.url,
            "https://document.invalid/dir/page?old=2#start"
        ));
    }
    #[test]
    fn wrapped_transport_failures_classify_without_exposing_request_urls() {
        let timeout = anyhow::Error::new(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "https://user:secret@example.com/private?token=hidden",
        ))
        .context("response body");
        assert_eq!(
            transport_failure(&timeout).as_deref(),
            Some("Request timed out")
        );
        let failure = anyhow::Error::new(std::io::Error::other(
            "https://user:secret@example.com/private?token=hidden",
        ));
        assert_eq!(
            transport_failure(&failure).as_deref(),
            Some("Request failed")
        );
        assert!(transport_failure(&anyhow::anyhow!("Resource exceeds byte limit")).is_none());
    }
    #[test]
    fn discovery_metadata_cannot_remove_http_policies_or_exceed_policy_bounds() {
        let mut page = cached();
        page.request.csp = vec!["script-src 'none'; base-uri 'none'".into()];
        // A compromised discovery worker can return no policy, or a permissive
        // policy. Neither may discard the broker's actual HTTP response header.
        append_document_policies(&mut page.request.csp, &[]).unwrap();
        append_document_policies(&mut page.request.csp, &["script-src *; base-uri *".into()])
            .unwrap();
        assert!(Broker::navigation_target(&page, &request("/next", None)).is_err());
        let policy = crate::csp::Policy::new(&page.url, &page.request.csp);
        assert!(!policy.base(&url::Url::parse("https://document.invalid/forged/").unwrap()));
        assert!(!policy.resource(
            &url::Url::parse("https://document.invalid/forged.js").unwrap(),
            true,
            None
        ));
        let count = page.request.csp.len();
        append_document_policies(&mut page.request.csp, &["script-src *; base-uri *".into()])
            .unwrap();
        assert_eq!(page.request.csp.len(), count);
        assert!(append_document_policies(&mut page.request.csp, &["bad\npolicy".into()]).is_err());
        let mut full = (0..32)
            .map(|i| format!("script-src https://host{i}.invalid"))
            .collect();
        assert!(append_document_policies(&mut full, &["script-src *".into()]).is_err());
        assert_eq!(full.len(), 32);
    }
    #[test]
    fn forged_navigation_cannot_bypass_disabled_scripts_csp_or_url_limits() {
        let mut page = cached();
        for target in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,bad",
            "https://user:secret@example.com/",
            "/bad\npath",
        ] {
            assert!(
                Broker::navigation_target(&page, &request(target, None)).is_err(),
                "{target}"
            );
        }
        assert!(Broker::navigation_target(&page, &request(&"é".repeat(4097), None)).is_err());
        page.request.javascript = false;
        assert!(Broker::navigation_target(&page, &request("/next", None)).is_err());
        page.request.javascript = true;
        for policy in [
            "script-src 'none'",
            "default-src 'none'",
            "sandbox",
            "sandbox allow-same-origin",
            "sandbox allow-scripts",
        ] {
            page.request.csp = vec![policy.into()];
            assert!(
                Broker::navigation_target(&page, &request("/next", None)).is_err(),
                "{policy}"
            );
        }
        page.request.csp = vec!["sandbox allow-scripts allow-same-origin".into()];
        assert!(Broker::navigation_target(&page, &request("/next", None)).is_ok());
    }
}
