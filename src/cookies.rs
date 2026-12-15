//! Cookie policy adds request context and quotas to the RFC cookie store.
use cookie_store::CookieStore;
use reqwest::{cookie::CookieStore as CookieProvider, header::HeaderValue};
use std::sync::{Arc, Mutex};
use url::Url;
#[derive(Default, Clone)]
struct Context {
    initiator: Option<(String, String)>,
    navigation: bool,
    safe_method: bool,
}
pub struct Jar {
    pub store: Arc<Mutex<CookieStore>>,
    context: Mutex<Context>,
}
fn site(url: &Url) -> (String, String) {
    let host = url.host_str().unwrap_or("");
    (
        url.scheme().to_owned(),
        psl::domain_str(host).unwrap_or(host).to_owned(),
    )
}
impl Jar {
    pub fn new(store: CookieStore) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            context: Mutex::new(Context::default()),
        }
    }
    /// Concurrent browser operations share cookies, but not their SameSite context.
    pub fn fork(&self, initiator: Option<&str>, navigation: bool) -> Self {
        let jar = Self {
            store: self.store.clone(),
            context: Mutex::new(Context::default()),
        };
        jar.context(initiator, navigation, true);
        jar
    }
    pub fn context(&self, initiator: Option<&str>, navigation: bool, safe_method: bool) {
        if let Ok(mut context) = self.context.lock() {
            *context = Context {
                initiator: initiator.and_then(|s| Url::parse(s).ok()).map(|u| site(&u)),
                navigation,
                safe_method,
            };
        }
    }
}
impl CookieProvider for Jar {
    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        let Ok(mut store) = self.store.lock() else {
            return;
        };
        for header in headers.take(128) {
            let Ok(text) = header.to_str() else {
                continue;
            };
            if text.len() > 4096 {
                continue;
            }
            let Ok(cookie) = cookie_store::RawCookie::parse(text) else {
                continue;
            };
            let secure = cookie.secure() == Some(true);
            if secure && url.scheme() != "https" {
                continue;
            }
            if cookie.same_site().is_some_and(|s| s.is_none()) && !secure {
                continue;
            }
            if cookie.name().starts_with("__Secure-") && (!secure || url.scheme() != "https") {
                continue;
            }
            if cookie.name().starts_with("__Host-")
                && (!secure
                    || url.scheme() != "https"
                    || cookie.domain().is_some()
                    || cookie.path() != Some("/"))
            {
                continue;
            }
            if let Some(domain) = cookie.domain() {
                let domain = domain.trim_start_matches('.').to_ascii_lowercase();
                if psl::suffix(domain.as_bytes())
                    .is_some_and(|suffix| suffix.as_bytes() == domain.as_bytes())
                {
                    continue;
                }
            }
            // Keep existing sessions rather than evicting them for hostile origins.
            let Ok(parsed) = cookie_store::Cookie::try_from_raw_cookie(&cookie, url) else {
                continue;
            };
            if url.scheme() != "https"
                && store.iter_unexpired().any(|old| {
                    old.secure() == Some(true)
                        && old.name() == cookie.name()
                        && old.domain.matches(url)
                })
            {
                continue;
            }
            let existing = parsed.domain.as_cow().is_some_and(|domain| {
                store
                    .get_any(&domain, &parsed.path, cookie.name())
                    .is_some()
            });
            if !existing && store.iter_unexpired().count() >= 512 {
                continue;
            }
            let _ = store.parse(text, url);
        }
    }
    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        let context = self.context.lock().ok()?.clone();
        let store = self.store.lock().ok()?;
        // Schemeful sites use the public suffix list; ports do not affect SameSite.
        let same = context
            .initiator
            .as_ref()
            .is_none_or(|origin| *origin == site(url));
        let value = store
            .matches(url)
            .into_iter()
            .filter(|cookie| match cookie.same_site() {
                Some(s) if s.is_strict() => same,
                Some(s) if s.is_none() => cookie.secure() == Some(true),
                _ => same || (context.navigation && context.safe_method),
            })
            .map(|c| format!("{}={}", c.name(), c.value()))
            .collect::<Vec<_>>()
            .join("; ");
        if value.is_empty() {
            None
        } else {
            HeaderValue::from_str(&value).ok()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn set(jar: &Jar, url: &Url, value: &str) {
        let header = HeaderValue::from_str(value).unwrap();
        jar.set_cookies(&mut std::iter::once(&header), url);
    }
    #[test]
    fn concurrent_contexts_share_storage_without_sharing_samesite_decisions() {
        let jar = Jar::new(CookieStore::default());
        let origin = Url::parse("https://example.com/").unwrap();
        set(&jar, &origin, "strict=1; SameSite=Strict; Path=/");
        let download = jar.fork(Some("https://other.test/"), true);
        jar.context(Some("https://example.com/"), true, true);
        assert!(jar.cookies(&origin).is_some());
        assert!(download.cookies(&origin).is_none());
        set(
            &download,
            &origin,
            "shared=1; SameSite=None; Secure; Path=/",
        );
        assert!(jar
            .cookies(&origin)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("shared=1"));
    }
    #[test]
    fn domain_secure_prefix_and_samesite_policy() {
        let jar = Jar::new(CookieStore::default());
        let origin = Url::parse("https://example.com/").unwrap();
        for value in [
            "strict=1; SameSite=Strict; Path=/",
            "lax=1; SameSite=Lax; Path=/",
            "none=1; SameSite=None; Secure; Path=/",
            "bad=1; Domain=com",
            "__Host-invalid=1; Secure; Domain=example.com; Path=/",
        ] {
            set(&jar, &origin, value);
        }
        jar.context(Some("https://other.test"), true, true);
        let cookies = jar.cookies(&origin).unwrap().to_str().unwrap().to_owned();
        assert!(!cookies.contains("strict="));
        assert!(cookies.contains("lax="));
        assert!(cookies.contains("none="));
        assert!(!cookies.contains("bad="));
        assert!(!cookies.contains("invalid="));
        jar.context(Some("https://other.test"), true, false);
        let cookies = jar.cookies(&origin).unwrap().to_str().unwrap().to_owned();
        assert!(!cookies.contains("lax="));
        set(
            &jar,
            &Url::parse("http://example.com/").unwrap(),
            "insecure=1; Secure",
        );
        assert!(!jar
            .cookies(&origin)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("insecure="));
    }
}
