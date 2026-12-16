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
}
impl Clients {
    pub fn new() -> Result<Self> {
        let build = || {
            http_client()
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
            site: build()?,
            anonymous: build()?,
        })
    }
}

type Admission = Box<dyn Fn(&Url) -> Result<()> + Send>;

pub struct Exchange {
    client: Client,
    jar: Option<Arc<crate::cookies::Jar>>,
    method: Method,
    url: Url,
    headers: HeaderMap,
    body: Option<Vec<u8>>,
    timeout: Duration,
    admit: Option<Admission>,
    cancelled: Option<Arc<AtomicBool>>,
}

pub struct Answer {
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
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(std::io::Error::from(std::io::ErrorKind::TimedOut).into());
            }
            let mut request = self
                .client
                .request(self.method.clone(), self.url.clone())
                .headers(self.headers.clone())
                .timeout(remaining);
            if let Some(cookie) = self.jar.as_ref().and_then(|jar| jar.cookies(&self.url)) {
                request = request.header(header::COOKIE, cookie);
            }
            if let Some(body) = &self.body {
                request = request.body(body.clone());
            }
            let response = request.send()?;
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
                self.body = None;
                self.headers.remove(header::CONTENT_TYPE);
                self.headers.remove(header::ORIGIN);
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
