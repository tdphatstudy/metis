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
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        bail!("Only HTTP(S) URLs without embedded credentials are supported");
    }
    Ok(())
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
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let encoding = content_type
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
        .unwrap_or(encoding_rs::UTF_8);
    let mut bytes = Vec::new();
    let result = response.take((limit + 1) as u64).read_to_end(&mut bytes);
    // Failed/truncated reads still spend the document's budget. Charge both
    // received bytes and UTF-8 expansion, capped at the remaining allowance.
    *consumed = bytes.len().min(limit);
    result?;
    if bytes.len() > limit {
        bail!("Resource exceeds byte limit");
    }
    let (decoded, _, _) = encoding.decode(&bytes);
    *consumed = (*consumed).max(decoded.len().min(limit));
    if decoded.len() > limit {
        bail!("Decoded resource exceeds byte limit");
    }
    Ok(decoded.into_owned())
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
#[derive(Clone)]
struct Cached {
    request: RenderRequest,
    url: String,
    warnings: Vec<String>,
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
        })
    }
    pub fn select(&mut self, key: (u64, u64)) {
        self.key = key;
    }
    pub fn suspend(&mut self) {
        self.active = None;
    }
    pub fn close(&mut self, id: u64) {
        self.cache.retain(|(tab, _), _| *tab != id);
        self.images.retain(|(tab, _), _| *tab != id);
        if self.active.as_ref().is_some_and(|(key, _)| key.0 == id) {
            self.active = None;
        }
    }
    pub fn command(&mut self, command: crate::protocol::Command) -> Result<crate::protocol::Reply> {
        let cached = self
            .cache
            .get(&self.key)
            .context("Document is no longer cached; reload the page")?
            .clone();
        if self.active.as_ref().is_none_or(|(key, _)| *key != self.key) {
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
            page.url = cached.url;
            page.warnings.extend(cached.warnings);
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
            .load_page(address, width, height, javascript, submission)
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
        let client = http_client()
            .cookie_provider(self.cookies.clone())
            .timeout(std::time::Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::custom(move |attempt| {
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
        let response = request.send()?;
        let status = response.status();
        if response
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.to_ascii_lowercase().starts_with("attachment"))
        {
            return Ok(Outcome::Download(response.error_for_status()?));
        }
        let final_url = response.url().clone();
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
        let html = read(response, self.limits.page_bytes)?;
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
        };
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
        })?;
        request.csp = page.policies.clone();
        let policy = crate::csp::Policy::new(final_url.as_str(), &request.csp);
        let resource_base = url::Url::parse(&page.base_url)?;
        self.cookies.context(Some(final_url.as_str()), false, true);
        let allowed_origin = final_url.origin();
        let resource_client = http_client()
            .cookie_provider(self.cookies.clone())
            .timeout(std::time::Duration::from_secs(10))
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
        if javascript {
            // Under the shared byte ceiling, a large stylesheet must not starve
            // all classic scripts. This changes fetch priority only: the worker
            // still executes scripts and cascades styles in document order.
            resources.sort_by_key(|resource| !resource.script);
        }
        for resource in resources {
            if resource.script && !javascript {
                continue;
            }
            if start.elapsed() > std::time::Duration::from_secs(20)
                || total >= self.limits.resource_bytes
            {
                warnings.push("Resource budget reached".into());
                break;
            }
            let target = match resource_base.join(&resource.target) {
                Ok(u) => u,
                Err(_) => continue,
            };
            // Until cross-origin policy is complete, do not run third-party scripts
            // or load third-party styles. Redirects must stay on the same origin too.
            if !policy.resource_integrity(
                &target,
                resource.script,
                resource.nonce.as_deref(),
                resource.integrity.as_deref(),
            ) {
                warnings.push("Resource blocked by CSP".into());
                continue;
            }
            if http_url(&target).is_err() || target.origin() != final_url.origin() {
                warnings.push("Cross-origin resource blocked".into());
                continue;
            }
            if request.resources.contains_key(&resource.target) {
                continue;
            }
            let mut consumed = 0;
            let result = (|| -> Result<String> {
                let response = resource_client.get(target).send()?.error_for_status()?;
                if response.url().origin() != final_url.origin() {
                    bail!("Cross-origin resource redirect blocked");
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
                let body =
                    read_counted(response, self.limits.resource_bytes - total, &mut consumed)?;
                if resource
                    .integrity
                    .as_ref()
                    .is_some_and(|s| !crate::csp::integrity_matches(s, &body))
                {
                    bail!("Resource integrity mismatch");
                }
                Ok(body)
            })();
            total += consumed;
            match result {
                Ok(body) => {
                    request.resources.insert(resource.target.clone(), body);
                }
                Err(error) => {
                    // reqwest errors may contain full URLs (including credentials
                    // or query tokens). Keep transport diagnostics independent of URLs.
                    let detail = if let Some(error) = error.downcast_ref::<reqwest::Error>() {
                        if let Some(status) = error.status() {
                            format!("HTTP {}", status.as_u16())
                        } else if error.is_timeout() {
                            "Request timed out".into()
                        } else {
                            "Request failed".into()
                        }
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
        request.javascript = javascript && is_html;
        let mut worker = crate::worker::Worker::spawn(&request.limits)?;
        page = worker.render(request.clone())?;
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
