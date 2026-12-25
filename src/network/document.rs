//! The broker decides policy before dispatch. Only HTTP and bounded reads
//! run concurrently. Parsing and all renderer state remain on the serial path.
use super::{
    exchange, http_url, read_document, read_image, read_video, Body, Broker, Exchange, Submission,
};
use anyhow::{bail, Context, Result};
use std::{
    sync::{atomic::AtomicBool, Arc},
    time::Instant,
};
use url::Url;

pub enum Load {
    Fragment(Box<crate::engine::Page>),
    Fetch(Box<Transfer>),
}

pub struct Transfer {
    exchange: Exchange,
    post: Option<Submission>,
    logins: Arc<super::auth::Credentials>,
    /// The session's budget; the address that finally answers may be given a larger one.
    limits: crate::limits::Limits,
    script_navigation: bool,
    downloads_allowed: bool,
}

pub enum Document {
    Text(Box<Text>),
    Image(Vec<u8>, Url),
    Video(Vec<u8>, Url),
    Download(reqwest::blocking::Response),
}

#[derive(Clone)]
pub struct Text {
    pub(super) html: String,
    /// Only the start of the document: the rest was over the byte limit.
    pub(super) cut: bool,
    pub(super) is_html: bool,
    pub(super) headers: Vec<String>,
    pub(super) final_url: Url,
    pub(super) status: reqwest::StatusCode,
    /// A service in front of the site says it answered in the site's place.
    pub(super) mitigated: bool,
    pub(super) challenge: Option<super::auth::Challenge>,
    pub(super) method: reqwest::Method,
    pub(super) redirected: bool,
    pub(super) navigation_start: Instant,
    pub(super) time_origin_ms: Option<u64>,
    pub(super) response_start_ms: u32,
    pub(super) response_end_ms: u32,
}

/// Whether a page may send a form, or have its answer lead, to `target`. Another site is
/// fine; dropping from HTTPS to HTTP or entering the reader's own network is not.
fn crosses_safely(source: &Url, target: &Url) -> bool {
    source.origin() == target.origin()
        || ((source.scheme() != "https" || target.scheme() == "https")
            && !super::private_network_blocked(source, target))
}

impl Broker {
    pub(super) fn prepare_transfer(
        &self,
        address: &str,
        initiator: Option<&str>,
        submission: Option<Submission>,
        script_navigation: bool,
        downloads_allowed: bool,
    ) -> Result<Transfer> {
        let mut url = url::Url::parse(address)?;
        http_url(&url)?;
        crate::admin::policy().check(&url)?;
        let mut form_policy = None;
        let form_source = if let Some(form) = &submission {
            let source = url::Url::parse(&form.source)?;
            if let Some(cached) = self
                .cache
                .iter()
                .find(|((id, _), c)| *id == self.key.0 && c.url == source.as_str())
                .map(|(_, c)| c)
            {
                let policy = crate::csp::Policy::new(&cached.request.base_url, &cached.request.csp);
                if !policy.form(&url) {
                    bail!("Form action blocked by CSP");
                }
                form_policy = Some(policy);
            }
            if !crosses_safely(&source, &url)
                || (form.upload_field.is_some() && source.origin() != url.origin())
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
            Some(source)
        } else {
            None
        };
        // HTTP requests omit fragments, but the committed document URL retains
        // the initiating fragment (or an explicit redirect fragment).
        let timeout = self
            .chains
            .get(&self.key.0)
            .map(|(_, start)| std::time::Duration::from_secs(20).saturating_sub(start.elapsed()))
            .unwrap_or(std::time::Duration::from_secs(15))
            .min(std::time::Duration::from_secs(15));
        if timeout.is_zero() {
            bail!("Automatic navigation deadline exceeded");
        }
        let jar = self.cookies.fork(initiator, true);
        if submission
            .as_ref()
            .is_some_and(|form| form.method == "POST")
        {
            jar.context(initiator, true, false);
        }
        let mut content_type = "application/x-www-form-urlencoded".to_owned();
        let (method, body) = match &submission {
            Some(form) if form.upload_field.is_some() || form.file.is_some() => {
                let (mime, bytes) = super::upload::encode(form, &url)?;
                content_type = mime;
                (reqwest::Method::POST, Some(bytes))
            }
            Some(form) => {
                let encoded = url::form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(&form.fields)
                    .finish();
                if form.method == "POST" {
                    (reqwest::Method::POST, Some(encoded.into_bytes()))
                } else {
                    url.set_query(Some(&encoded));
                    (reqwest::Method::GET, None)
                }
            }
            None => (reqwest::Method::GET, None),
        };
        // A form a public page sends must not reach the reader's own network by a name that
        // resolves there. Following a link or typing an address stays the reader's choice.
        let client = match &form_source {
            Some(source) => self.clients.for_document(source, true),
            None => &self.clients.site,
        };
        let upload = submission
            .as_ref()
            .is_some_and(|form| form.upload_field.is_some());
        let mut exchange = Exchange::new(client, method, url, timeout)
            .cookies(Arc::new(jar))
            .logins(self.logins.clone())
            .header(
                reqwest::header::ACCEPT,
                "text/html,application/xhtml+xml,*/*;q=0.8",
            )?;
        if let Some(body) = body {
            if let Some(source) = &form_source {
                exchange = exchange.header(
                    reqwest::header::ORIGIN,
                    &source.origin().ascii_serialization(),
                )?;
            }
            exchange = exchange
                .header(reqwest::header::CONTENT_TYPE, &content_type)?
                .body(body);
        }
        let exchange = exchange.follow(move |next| {
            // Sign-in answers a form by sending the reader on to another site.
            if http_url(next).is_err()
                || form_source.as_ref().is_some_and(|source| {
                    !crosses_safely(source, next)
                        || (upload && source.origin() != next.origin())
                        || form_policy
                            .as_ref()
                            .is_some_and(|policy| !policy.form(next))
                })
            {
                bail!("Disallowed redirect");
            }
            Ok(())
        });
        Ok(Transfer {
            exchange,
            post: submission.filter(|form| form.method == "POST"),
            logins: self.logins.clone(),
            limits: self.limits.clone(),
            script_navigation,
            downloads_allowed: downloads_allowed && !crate::admin::policy().no_downloads,
        })
    }
}

impl Transfer {
    pub(super) fn without_redirects(mut self) -> Self {
        self.exchange = self.exchange.follow(|_| bail!("Recovery redirect denied"));
        self
    }
    pub fn run(mut self, cancelled: Option<Arc<AtomicBool>>) -> Result<Document> {
        if let Some(flag) = &cancelled {
            self.exchange.cancel_on(flag.clone());
        }
        let navigation_start = std::time::Instant::now();
        let time_origin_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|duration| u64::try_from(duration.as_millis()).ok());
        let elapsed_ms = || navigation_start.elapsed().as_millis().min(120_000) as u32;
        let exchange::Answer {
            method,
            response,
            redirected,
            fragment,
        } = self.exchange.send()?;
        let response_start_ms = elapsed_ms();
        let status = response.status();
        let mitigated = ["cf-mitigated", "x-amzn-waf-action"]
            .iter()
            .any(|name| response.headers().contains_key(*name));
        let mut challenge = self.logins.challenge(&response);
        if response
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.to_ascii_lowercase().starts_with("attachment"))
        {
            if !self.downloads_allowed {
                bail!("Downloads blocked by page sandbox policy");
            }
            return Ok(Document::Download(response.error_for_status()?));
        }
        let mut final_url = response.url().clone();
        final_url.set_fragment(fragment.as_deref());
        http_url(&final_url)?;
        if let Some(prompt) = &mut challenge {
            prompt.url = final_url.to_string();
            // A 303 (or 301/302 following a POST) has discarded the body already.
            if method == reqwest::Method::POST {
                prompt.post = self.post;
            }
        }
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
        if self.script_navigation
            && (content_type.starts_with("image/")
                || content_type.starts_with("video/")
                || content_type.split(';').next() == Some("application/ogg"))
        {
            bail!("Script navigation to media preview unsupported");
        }
        if content_type.starts_with("image/") {
            let bytes = read_image(response.error_for_status()?, cancelled)?;
            return Ok(Document::Image(bytes, final_url));
        }
        if content_type.starts_with("video/")
            || content_type.split(';').next() == Some("application/ogg")
        {
            crate::video::available()?;
            let bytes = read_video(response.error_for_status()?, cancelled)?;
            return Ok(Document::Video(bytes, final_url));
        }
        if !content_type.is_empty()
            && !content_type.starts_with("text/")
            && !content_type.starts_with("application/xhtml+xml")
            && challenge.is_none()
        {
            if !self.downloads_allowed {
                bail!("Downloads blocked by page sandbox policy");
            }
            return Ok(Document::Download(response.error_for_status()?));
        }
        let mime = content_type.split(';').next().unwrap_or("").trim();
        let is_html = matches!(mime, "text/html" | "application/xhtml+xml");
        let limits = crate::admin::limits_for(&final_url, &self.limits);
        let (html, cut) = read_document(
            &content_type,
            Body {
                reader: response,
                cancelled,
            },
            limits.page_bytes,
            // As for scripts and stylesheets: a site that does not fit gets the larger budget.
            || {
                crate::admin::raise(&final_url, &self.limits);
                crate::admin::limits_for(&final_url, &self.limits).page_bytes
            },
        )
        .context("Document read failed")?;
        let response_end_ms = elapsed_ms();
        Ok(Document::Text(Box::new(Text {
            html,
            cut,
            is_html,
            headers,
            final_url,
            status,
            mitigated,
            challenge,
            method,
            redirected,
            navigation_start,
            time_origin_ms,
            response_start_ms,
            response_end_ms,
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_may_cross_sites_but_not_leave_https_or_enter_the_private_network() {
        let allowed = |source: &str, target: &str| {
            crosses_safely(&Url::parse(source).unwrap(), &Url::parse(target).unwrap())
        };
        assert!(allowed("https://app.example/", "https://login.other/"));
        assert!(allowed("http://app.example/", "https://login.other/"));
        assert!(allowed("http://127.0.0.1:8000/", "http://localhost:9000/"));
        assert!(!allowed("https://app.example/", "http://app.example/"));
        assert!(!allowed("https://app.example/", "https://192.168.1.1/"));
        assert!(!allowed("http://app.example/", "http://localhost/"));
    }
}
