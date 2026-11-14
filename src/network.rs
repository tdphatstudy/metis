//! Network broker: workers never receive sockets or cookie/database access.
use crate::{engine::Page, protocol::RenderRequest};
use anyhow::{bail, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use std::io::Read;
use std::{path::Path, sync::Arc};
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
    response.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        bail!("Resource exceeds byte limit");
    }
    let (decoded, _, _) = encoding.decode(&bytes);
    Ok(decoded.into_owned())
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
pub struct Broker {
    cookies: Arc<crate::cookies::Jar>,
    db: Connection,
    active: Option<((u64, u64), crate::worker::Worker)>,
    cache: std::collections::BTreeMap<(u64, u64), Cached>,
    key: (u64, u64),
    limits: crate::limits::Limits,
}
pub enum Outcome {
    Page(Page),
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
        if result.is_err() {
            self.active = None;
        }
        let mut reply = result?;
        if let Some(page) = &mut reply.page {
            page.url = cached.url;
            page.warnings.extend(cached.warnings);
            page.validate()?;
        }
        Ok(reply)
    }
    pub fn load(
        &mut self,
        address: &str,
        width: usize,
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
            .load_page(address, width, javascript, submission)
            .and_then(|outcome| {
                if matches!(&outcome, Outcome::Download(_)) && !downloads_allowed {
                    bail!("Downloads blocked by page sandbox policy");
                }
                Ok(outcome)
            });
        if matches!(&result, Ok(Outcome::Download(_))) {
            // A download does not replace the current document or its VM.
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
        result
    }
    fn load_page(
        &mut self,
        address: &str,
        width: usize,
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
        let client = reqwest::blocking::Client::builder()
            .cookie_provider(self.cookies.clone())
            .timeout(std::time::Duration::from_secs(15))
            .user_agent(concat!("Metis/", env!("CARGO_PKG_VERSION")))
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
        let resource_client = reqwest::blocking::Client::builder()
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
        for resource in page.resources.iter().take(self.limits.resource_count) {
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
                let body = read(response, 1_000_000.min(self.limits.resource_bytes - total))?;
                if resource
                    .integrity
                    .as_ref()
                    .is_some_and(|s| !crate::csp::integrity_matches(s, &body))
                {
                    bail!("Resource integrity mismatch");
                }
                Ok(body)
            })();
            match result {
                Ok(body) => {
                    total += body.len();
                    request.resources.insert(resource.target.clone(), body);
                }
                Err(_) => warnings.push("Subresource unavailable".into()),
            }
        }
        request.javascript = javascript && is_html;
        let mut worker = crate::worker::Worker::spawn(&request.limits)?;
        page = worker.render(request.clone())?;
        self.active = Some((self.key, worker));
        self.cache.retain(|(id, _), _| *id != self.key.0);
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
        Ok(Outcome::Page(page))
    }
}
