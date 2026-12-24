//! One HTTP exchange over connections that outlive a page.
//!
//! The clients hold no cookies and follow no redirects. Both are decided here for
//! each request, so requests with different rules can share a connection instead of
//! paying for a TLS handshake each.
use super::http_client;
use anyhow::{bail, Result};
use reqwest::{
    blocking::{Client, Response},
    cookie::CookieStore as _,
    header::{self, HeaderMap, HeaderName, HeaderValue},
    Method, StatusCode,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use url::Url;

/// A server may redirect four times; the fifth redirect fails.
const MAX_HOPS: usize = 5;

#[derive(Clone)]
pub struct Clients {
    /// Documents and everything that may carry the profile's cookies.
    pub site: Client,
    /// Requests without cookies. Separate connections, so a server cannot link
    /// them to a signed-in session by the connection they arrive on.
    pub anonymous: Client,
    /// The same two, for requests a public page makes: their DNS lookups drop private
    /// addresses, so a public name cannot be rebound to the reader's own network.
    guarded_site: Client,
    guarded_anonymous: Client,
}
impl Clients {
    pub fn new() -> Result<Self> {
        let build = |guarded: bool| {
            let builder = http_client();
            let builder = if guarded {
                builder.dns_resolver(Arc::new(super::guard::PublicOnly))
            } else {
                builder
            };
            builder
                .connect_timeout(Duration::from_secs(10))
                // Everything for one site may share a connection. When the network drops
                // it silently, close it instead of letting each request wait on it.
                .tcp_keepalive(Duration::from_secs(5))
                .tcp_keepalive_interval(Duration::from_secs(2))
                .tcp_user_timeout(Duration::from_secs(6))
                .pool_idle_timeout(Duration::from_secs(30))
                .timeout(None)
                .redirect(reqwest::redirect::Policy::none())
                .build()
        };
        Ok(Self {
            site: build(false)?,
            anonymous: build(false)?,
            guarded_site: build(true)?,
            guarded_anonymous: build(true)?,
        })
    }
    /// The client for a request a document makes. A document on a public address gets the
    /// guarded one; a local development page keeps plain DNS, since its neighbours are private.
    pub fn for_document(&self, document: &Url, credentials: bool) -> &Client {
        let guarded = !super::is_private_host(document);
        match (guarded, credentials) {
            (true, true) => &self.guarded_site,
            (true, false) => &self.guarded_anonymous,
            (false, true) => &self.site,
            (false, false) => &self.anonymous,
        }
    }
}

type Admission = Box<dyn Fn(&Url) -> Result<()> + Send>;

pub struct Exchange {
    client: Client,
    jar: Option<Arc<crate::cookies::Jar>>,
    logins: Option<Arc<super::auth::Credentials>>,
    method: Method,
    url: Url,
    headers: HeaderMap,
    body: Option<Vec<u8>>,
    timeout: Duration,
    admit: Option<Admission>,
    cancelled: Option<Arc<AtomicBool>>,
}

pub struct Answer {
    /// The actual method on the last hop, after any redirect rewrites.
    pub method: Method,
    pub response: Response,
    pub redirected: bool,
    /// A redirect's own fragment, or the one the request started with.
    pub fragment: Option<String>,
}

impl Exchange {
    pub fn new(client: &Client, method: Method, url: Url, timeout: Duration) -> Self {
        Self {
            client: client.clone(),
            jar: None,
            logins: None,
            method,
            url,
            headers: HeaderMap::new(),
            body: None,
            timeout,
            admit: None,
            cancelled: None,
        }
    }
    pub fn cancel_on(&mut self, cancelled: Arc<AtomicBool>) {
        self.cancelled = Some(cancelled);
    }
    fn check_active(&self) -> Result<()> {
        if self
            .cancelled
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
        {
            bail!("Request superseded");
        }
        Ok(())
    }
    pub fn cookies(mut self, jar: Arc<crate::cookies::Jar>) -> Self {
        self.jar = Some(jar);
        self
    }
    /// Answer with the name and password known for the origin of each hop, if any.
    pub fn logins(mut self, logins: Arc<super::auth::Credentials>) -> Self {
        self.logins = Some(logins);
        self
    }
    /// Follow redirects that this check accepts. Without it a redirect is the answer.
    pub fn follow(mut self, admit: impl Fn(&Url) -> Result<()> + Send + 'static) -> Self {
        self.admit = Some(Box::new(admit));
        self
    }
    pub fn header(mut self, name: HeaderName, value: &str) -> Result<Self> {
        self.headers.insert(name, HeaderValue::from_str(value)?);
        Ok(self)
    }
    pub fn body(mut self, body: Vec<u8>) -> Self {
        self.body = Some(body);
        self
    }
    /// The timeout covers every hop and, as the last hop's own timeout, its body.
    pub fn send(mut self) -> Result<Answer> {
        let deadline = Instant::now() + self.timeout;
        let mut fragment = self.url.fragment().map(str::to_owned);
        for hop in 0.. {
            self.check_active()?;
            // Every hop: a redirect must not lead where the first request could not go.
            crate::admin::policy().check(&self.url)?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(std::io::Error::from(std::io::ErrorKind::TimedOut).into());
            }
            let request = |timeout: Duration| {
                let mut request = self
                    .client
                    .request(self.method.clone(), self.url.clone())
                    .headers(self.headers.clone())
                    .timeout(timeout);
                if let Some(cookie) = self.jar.as_ref().and_then(|jar| jar.cookies(&self.url)) {
                    request = request.header(header::COOKIE, cookie);
                }
                let login = self
                    .logins
                    .as_ref()
                    .filter(|_| !self.headers.contains_key(header::AUTHORIZATION))
                    .and_then(|logins| logins.get(&self.url));
                if let Some(login) = login {
                    request = request.basic_auth(login.user, Some(login.password));
                }
                if let Some(body) = &self.body {
                    request = request.body(body.clone());
                }
                request
            };
            let response = match request(remaining).send() {
                // Nothing was sent if no connection was made, so a GET is safe to repeat.
                Err(error) if error.is_connect() && self.method == Method::GET => {
                    self.check_active()?;
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        return Err(error.into());
                    }
                    request(remaining).send()?
                }
                sent => sent?,
            };
            // Ignore late headers, including Set-Cookie and redirects.
            self.check_active()?;
            if let Some(jar) = &self.jar {
                let mut set = response.headers().get_all(header::SET_COOKIE).iter();
                jar.set_cookies(&mut set, &self.url);
            }
            let next = match (&self.admit, location(&response, &self.url)) {
                (Some(admit), Some(next)) => {
                    if hop + 1 >= MAX_HOPS {
                        bail!("Redirect limit exceeded");
                    }
                    admit(&next)?;
                    next
                }
                _ => {
                    return Ok(Answer {
                        method: self.method,
                        response,
                        redirected: hop > 0,
                        fragment,
                    })
                }
            };
            if let Some(value) = next.fragment() {
                fragment = Some(value.to_owned());
            }
            let status = response.status();
            if status == StatusCode::SEE_OTHER && self.method != Method::HEAD
                || matches!(status, StatusCode::MOVED_PERMANENTLY | StatusCode::FOUND)
                    && self.method == Method::POST
            {
                self.method = Method::GET;
                // The next hop is an ordinary visit, so Lax cookies go with it again.
                if let Some(jar) = &self.jar {
                    jar.now_safe();
                }
                self.body = None;
                self.headers.remove(header::CONTENT_TYPE);
                self.headers.remove(header::CONTENT_ENCODING);
                self.headers.remove(header::ORIGIN);
            }
            // As in the Fetch standard: once a request with an Origin header has left the
            // origin it was sent to, that header no longer names anyone.
            if next.origin() != self.url.origin() && self.headers.contains_key(header::ORIGIN) {
                self.headers
                    .insert(header::ORIGIN, HeaderValue::from_static("null"));
            }
            self.url = next;
        }
        unreachable!("the hop limit ends the loop")
    }
}

fn location(response: &Response, current: &Url) -> Option<Url> {
    if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        return None;
    }
    let value = response.headers().get(header::LOCATION)?;
    current
        .join(std::str::from_utf8(value.as_bytes()).ok()?)
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// How often a request connects to a server that drops every connection. For HTTPS that
    /// is a failed connection; for HTTP the request itself was already on its way.
    fn attempts(scheme: &str, method: Method) -> usize {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(AtomicUsize::new(0));
        let count = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                count.fetch_add(1, Ordering::SeqCst);
                drop(stream);
            }
        });
        let url = Url::parse(&format!("{scheme}://127.0.0.1:{port}/")).unwrap();
        let clients = Clients::new().unwrap();
        let result = Exchange::new(&clients.site, method, url, Duration::from_secs(5)).send();
        assert!(result.is_err());
        seen.load(Ordering::SeqCst)
    }

    #[test]
    fn only_a_get_that_never_connected_is_repeated_and_only_once() {
        assert_eq!(attempts("https", Method::GET), 2);
        assert_eq!(attempts("https", Method::POST), 1);
    }
}
