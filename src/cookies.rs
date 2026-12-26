//! Cookie policy adds request context and quotas to the RFC cookie store.
use anyhow::{bail, Context as _, Result};
use cookie_store::{Cookie, CookieStore};
use reqwest::{cookie::CookieStore as CookieProvider, header::HeaderValue};
use rusqlite::Connection;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use url::Url;
pub const MAX_COOKIES: usize = 512;
/// Serialized size of the whole jar, which is also the saved size limit.
pub const MAX_BYTES: usize = 1_000_000;
/// One site may not use up the room other sites need for their sessions.
const MAX_SITE_COOKIES: usize = 64;
const MAX_SITE_BYTES: usize = 128_000;
#[derive(Default, Clone)]
struct Context {
    initiator: Option<(String, String)>,
    navigation: bool,
    safe_method: bool,
}
pub struct Jar {
    store: Arc<Mutex<CookieStore>>,
    // Only the profile jar follows clears. Each request keeps its original
    // generation through every redirect, including requests made by downloads.
    generation: Arc<AtomicU64>,
    started: Option<u64>,
    context: Mutex<Context>,
    /// What the profile holds, so unchanged cookies are not written again.
    saved: Arc<Mutex<Vec<u8>>>,
}
/// The registrable domain. IP addresses have none: the suffix list would
/// otherwise reduce 10.0.0.1 and 127.0.0.1 to the same "0.1".
pub(crate) fn registrable(host: &str) -> &str {
    let address = host.trim_start_matches('[').trim_end_matches(']');
    if address.parse::<std::net::IpAddr>().is_ok() {
        return host;
    }
    psl::domain_str(host).unwrap_or(host)
}
fn site(url: &Url) -> (String, String) {
    (
        url.scheme().to_owned(),
        registrable(url.host_str().unwrap_or("")).to_owned(),
    )
}
/// Size of one cookie in the saved jar, including list indentation.
fn stored_size(cookie: &Cookie<'static>) -> usize {
    serde_json::to_vec_pretty(&[cookie]).map_or(usize::MAX, |data| data.len())
}
fn owner(cookie: &Cookie<'static>) -> Option<String> {
    cookie
        .domain
        .as_cow()
        .map(|domain| registrable(&domain).to_owned())
}
#[derive(Default, Clone, Copy)]
struct Usage {
    count: usize,
    bytes: usize,
}
impl Usage {
    fn replace(self, old: Option<usize>, new: usize) -> Self {
        Self {
            count: self.count + usize::from(old.is_none()),
            bytes: self
                .bytes
                .saturating_sub(old.unwrap_or(0))
                .saturating_add(new),
        }
    }
}
/// Totals for one batch of response headers.
#[derive(Default)]
struct Quota {
    total: Usage,
    sites: BTreeMap<String, Usage>,
}
impl Quota {
    fn measure(store: &CookieStore) -> Self {
        let mut quota = Self::default();
        for cookie in store.iter_unexpired() {
            if let Some(owner) = owner(cookie) {
                quota.record(owner, None, stored_size(cookie));
            }
        }
        quota
    }
    /// A replacement that does not grow is always admitted, so a jar saved by an
    /// older version with looser limits keeps working.
    fn admits(&self, owner: &str, old: Option<usize>, new: usize) -> bool {
        if old.is_some_and(|old| new <= old) {
            return true;
        }
        let total = self.total.replace(old, new);
        let site = self
            .sites
            .get(owner)
            .copied()
            .unwrap_or_default()
            .replace(old, new);
        total.bytes <= MAX_BYTES
            && site.bytes <= MAX_SITE_BYTES
            && (old.is_some() || (total.count <= MAX_COOKIES && site.count <= MAX_SITE_COOKIES))
    }
    fn record(&mut self, owner: String, old: Option<usize>, new: usize) {
        self.total = self.total.replace(old, new);
        let site = self.sites.entry(owner).or_default();
        *site = site.replace(old, new);
    }
    fn forget(&mut self, owner: &str, old: usize) {
        for usage in [Some(&mut self.total), self.sites.get_mut(owner)]
            .into_iter()
            .flatten()
        {
            usage.count = usage.count.saturating_sub(1);
            usage.bytes = usage.bytes.saturating_sub(old);
        }
    }
}
/// The cookie store keeps expired entries until they are overwritten.
fn remove_expired(store: &mut CookieStore) {
    let expired: Vec<_> = store
        .iter_any()
        .filter(|cookie| cookie.is_expired())
        .filter_map(|cookie| {
            Some((
                cookie.domain.as_cow()?.into_owned(),
                String::from(&cookie.path),
                cookie.name().to_owned(),
            ))
        })
        .collect();
    for (domain, path, name) in expired {
        store.remove(&domain, &path, &name);
    }
}
impl Jar {
    pub fn new(store: CookieStore) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            generation: Arc::default(),
            started: None,
            context: Mutex::new(Context::default()),
            saved: Arc::default(),
        }
    }
    /// Concurrent browser operations share cookies, but not their SameSite context.
    pub fn fork(&self, initiator: Option<&str>, navigation: bool) -> Self {
        let jar = Self {
            store: self.store.clone(),
            generation: self.generation.clone(),
            started: Some(
                self.started
                    .unwrap_or_else(|| self.generation.load(Ordering::Acquire)),
            ),
            context: Mutex::new(Context::default()),
            saved: self.saved.clone(),
        };
        jar.context(initiator, navigation, true);
        jar
    }
    /// Saves persistent cookies. The lock is held while writing so that an older
    /// snapshot from another thread cannot replace a newer one.
    pub fn persist(&self, db: &Connection) -> Result<()> {
        let store = self
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("Cookie store lock failed"))?;
        let mut data = Vec::new();
        cookie_store::serde::json::save(&store, &mut data)
            .map_err(|_| anyhow::anyhow!("Cannot serialize cookies"))?;
        if data.len() > MAX_BYTES {
            bail!("Cookie storage quota exceeded");
        }
        let mut saved = self
            .saved
            .lock()
            .map_err(|_| anyhow::anyhow!("Cookie store lock failed"))?;
        if *saved == data {
            return Ok(());
        }
        db.execute(
            "INSERT INTO cookie_store(id,data) VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET data=excluded.data",
            rusqlite::params![data],
        )
        .context("Cannot save profile cookies")?;
        *saved = data;
        Ok(())
    }
    /// Removes every cookie, including session cookies. Nothing is removed from
    /// memory unless the saved copy is gone, so they cannot return on restart.
    pub fn clear(&self, db: &Connection) -> Result<()> {
        let mut store = self
            .store
            .lock()
            .map_err(|_| anyhow::anyhow!("Cookie store lock failed"))?;
        db.execute("DELETE FROM cookie_store", [])
            .context("Cannot clear saved cookies")?;
        if let Ok(mut saved) = self.saved.lock() {
            saved.clear();
        }
        store.clear();
        self.generation.fetch_add(1, Ordering::Release);
        Ok(())
    }
    /// Grows each time the reader clears cookies and site data.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
    // Check while holding the store lock so a clear cannot race a write.
    fn current(&self) -> bool {
        self.started
            .is_none_or(|start| start == self.generation.load(Ordering::Acquire))
    }
    /// `document.cookie` for the document at `url`. HttpOnly cookies stay unknown to it.
    pub fn script_text(&self, url: &Url) -> String {
        let Ok(store) = self.store.lock() else {
            return String::new();
        };
        let mut text = String::new();
        for cookie in store.matches(url) {
            // A name or value from a header could otherwise forge another entry.
            if cookie.http_only() == Some(true)
                || cookie.name().contains([';', '='])
                || cookie.value().contains(';')
            {
                continue;
            }
            if text.len() + cookie.name().len() + cookie.value().len() + 3
                > crate::protocol::STORAGE_BYTES
            {
                break;
            }
            if !text.is_empty() {
                text.push_str("; ");
            }
            text.push_str(cookie.name());
            text.push('=');
            text.push_str(cookie.value());
        }
        text
    }
    /// Apply what a script of the document at `url` assigned to `document.cookie`.
    pub fn write_from_script(&self, url: &Url, writes: &[String]) {
        let Ok(mut store) = self.store.lock() else {
            return;
        };
        if !self.current() {
            return;
        }
        remove_expired(&mut store);
        let mut quota = Quota::measure(&store);
        for text in writes.iter().take(crate::protocol::COOKIE_WRITES) {
            if !text.chars().any(char::is_control) {
                admit(&mut store, &mut quota, text, url, true);
            }
        }
    }
    /// A redirect turned this request's method into GET.
    pub fn now_safe(&self) {
        if let Ok(mut context) = self.context.lock() {
            context.safe_method = true;
        }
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
/// Store one `Set-Cookie` text, or ignore it. A script may neither set an HttpOnly
/// cookie nor replace one.
fn admit(store: &mut CookieStore, quota: &mut Quota, text: &str, url: &Url, script: bool) {
    if text.len() > 4096 {
        return;
    }
    let Ok(cookie) = cookie_store::RawCookie::parse(text) else {
        return;
    };
    let secure = cookie.secure() == Some(true);
    if secure && url.scheme() != "https" {
        return;
    }
    if cookie.same_site().is_some_and(|s| s.is_none()) && !secure {
        return;
    }
    if cookie.name().starts_with("__Secure-") && (!secure || url.scheme() != "https") {
        return;
    }
    if cookie.name().starts_with("__Host-")
        && (!secure
            || url.scheme() != "https"
            || cookie.domain().is_some()
            || cookie.path() != Some("/"))
    {
        return;
    }
    if let Some(domain) = cookie.domain() {
        let domain = domain.trim_start_matches('.').to_ascii_lowercase();
        if psl::suffix(domain.as_bytes())
            .is_some_and(|suffix| suffix.as_bytes() == domain.as_bytes())
        {
            return;
        }
    }
    // Keep existing sessions rather than evicting them for hostile origins.
    let Ok(parsed) = cookie_store::Cookie::try_from_raw_cookie(&cookie, url) else {
        return;
    };
    if url.scheme() != "https"
        && store.iter_unexpired().any(|old| {
            old.secure() == Some(true) && old.name() == cookie.name() && old.domain.matches(url)
        })
    {
        return;
    }
    let parsed = parsed.into_owned();
    let (Some(domain), Some(owner)) = (
        parsed.domain.as_cow().map(|domain| domain.into_owned()),
        owner(&parsed),
    ) else {
        return;
    };
    let path = String::from(&parsed.path);
    let name = parsed.name().to_owned();
    if script
        && (parsed.http_only() == Some(true)
            || store
                .get_any(&domain, &path, &name)
                .is_some_and(|old| !old.is_expired() && old.http_only() == Some(true)))
    {
        return;
    }
    let old = store.get_any(&domain, &path, &name).map(stored_size);
    let new = stored_size(&parsed);
    // A server deletes a cookie by sending an expired one.
    if !parsed.is_expired() && !quota.admits(&owner, old, new) {
        return;
    }
    match store.insert(parsed, url) {
        Ok(cookie_store::StoreAction::ExpiredExisting) => {
            store.remove(&domain, &path, &name);
            quota.forget(&owner, old.unwrap_or(0));
        }
        Ok(_) => quota.record(owner, old, new),
        Err(_) => {}
    }
}
impl CookieProvider for Jar {
    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        let Ok(mut store) = self.store.lock() else {
            return;
        };
        if !self.current() {
            return;
        }
        remove_expired(&mut store);
        let mut quota = Quota::measure(&store);
        for header in headers.take(128) {
            if let Ok(text) = header.to_str() {
                admit(&mut store, &mut quota, text, url, false);
            }
        }
    }
    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        let context = self.context.lock().ok()?.clone();
        let store = self.store.lock().ok()?;
        if !self.current() {
            return None;
        }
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
            // Scripts may store UTF-8 values, which `from_str` would refuse for all of them.
            HeaderValue::from_bytes(value.as_bytes()).ok()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn database() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE cookie_store(id INTEGER PRIMARY KEY CHECK(id=1), data BLOB NOT NULL)",
        )
        .unwrap();
        db
    }
    fn count(jar: &Jar) -> usize {
        jar.store.lock().unwrap().iter_unexpired().count()
    }
    fn saved(db: &Connection) -> String {
        db.query_row("SELECT data FROM cookie_store", [], |row| {
            row.get::<_, Vec<u8>>(0)
        })
        .map(|data| String::from_utf8(data).unwrap())
        .unwrap_or_default()
    }
    #[test]
    fn one_site_cannot_use_up_the_cookie_count() {
        let jar = Jar::new(CookieStore::default());
        // Subdomains and ports share their registrable domain's allowance.
        for index in 0..600 {
            let url = Url::parse(&format!("https://s{}.hostile.test/", index % 7)).unwrap();
            set(&jar, &url, &format!("c{index}=1; Max-Age=999; Path=/"));
        }
        assert_eq!(count(&jar), MAX_SITE_COOKIES);
        let bank = Url::parse("https://bank.example/").unwrap();
        set(&jar, &bank, "session=ok; Path=/");
        assert_eq!(jar.cookies(&bank).unwrap(), "session=ok");
    }
    #[test]
    fn jar_always_fits_the_saved_size_limit() {
        let jar = Jar::new(CookieStore::default());
        let db = database();
        // Quotes double in JSON, so header length alone would undercount.
        let value = "\"".repeat(3900);
        for site in 0..40 {
            let url = Url::parse(&format!("https://hostile{site}.test/")).unwrap();
            let headers: Vec<_> = (0..64)
                .map(|index| format!("c{index}={value}; Max-Age=999; Path=/"))
                .map(|header| HeaderValue::from_str(&header).unwrap())
                .collect();
            jar.set_cookies(&mut headers.iter(), &url);
        }
        jar.persist(&db).unwrap();
        assert!(saved(&db).len() <= MAX_BYTES);
        assert!(count(&jar) > 64);
    }
    #[test]
    fn full_site_can_still_replace_and_delete_cookies() {
        let jar = Jar::new(CookieStore::default());
        let url = Url::parse("https://example.com/").unwrap();
        for index in 0..MAX_SITE_COOKIES {
            set(&jar, &url, &format!("c{index}=old; Path=/"));
        }
        set(&jar, &url, "extra=1; Path=/");
        set(&jar, &url, "c0=new-longer; Path=/");
        let header = jar.cookies(&url).unwrap();
        let header = header.to_str().unwrap();
        assert!(header.contains("c0=new-longer") && !header.contains("extra="));
        set(&jar, &url, "c1=; Max-Age=0; Path=/");
        set(&jar, &url, "extra=1; Path=/");
        let header = jar.cookies(&url).unwrap();
        let header = header.to_str().unwrap();
        assert!(header.contains("extra=1") && !header.contains("c1="));
        assert_eq!(count(&jar), MAX_SITE_COOKIES);
    }
    #[test]
    fn expired_cookies_do_not_accumulate() {
        let jar = Jar::new(CookieStore::default());
        let url = Url::parse("https://example.com/").unwrap();
        for index in 0..200 {
            set(&jar, &url, &format!("c{index}=1; Path=/"));
            set(&jar, &url, &format!("c{index}=; Max-Age=0; Path=/"));
        }
        assert_eq!(jar.store.lock().unwrap().iter_any().count(), 0);
    }
    #[test]
    fn clearing_removes_saved_and_session_cookies_or_neither() {
        let jar = Jar::new(CookieStore::default());
        let db = database();
        let url = Url::parse("https://example.com/").unwrap();
        set(&jar, &url, "saved=1; Max-Age=999; Path=/");
        set(&jar, &url, "session=1; Path=/");
        jar.persist(&db).unwrap();
        assert!(saved(&db).contains("saved=1"));
        db.execute_batch("CREATE TRIGGER refuse BEFORE DELETE ON cookie_store BEGIN SELECT RAISE(ABORT,'refused'); END").unwrap();
        assert!(jar.clear(&db).is_err());
        assert_eq!(count(&jar), 2);
        db.execute_batch("DROP TRIGGER refuse").unwrap();
        jar.clear(&db).unwrap();
        assert!(jar.cookies(&url).is_none());
        assert_eq!(saved(&db), "");
    }
    #[test]
    fn clearing_invalidates_prior_requests_including_redirects() {
        let jar = Jar::new(CookieStore::default());
        let db = database();
        let url = Url::parse("https://example.com/").unwrap();
        let old = jar.fork(Some(url.as_str()), false);
        jar.clear(&db).unwrap();
        let new = jar.fork(Some(url.as_str()), false);
        set(&new, &url, "login=new; Max-Age=999; Path=/");
        set(&old, &url, "login=old; Max-Age=999; Path=/");
        set(&old.fork(None, true), &url, "late=1; Max-Age=999; Path=/");
        assert!(old.cookies(&url).is_none());
        assert_eq!(new.cookies(&url).unwrap(), "login=new");
        jar.persist(&db).unwrap();
        assert!(saved(&db).contains("login=new"));
        assert!(!saved(&db).contains("late=1"));
    }
    #[test]
    fn ip_addresses_are_their_own_site() {
        let key = |address: &str| site(&Url::parse(address).unwrap());
        assert_ne!(key("http://10.0.0.1/"), key("http://127.0.0.1/"));
        assert_ne!(key("http://[2001:db8::1]/"), key("http://[2001:db8::2]/"));
        assert_eq!(key("https://a.example.com/"), key("https://example.com/"));
        assert_ne!(key("https://a.github.io/"), key("https://b.github.io/"));
    }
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
    #[test]
    fn scripts_neither_see_nor_replace_http_only_cookies() {
        let jar = Jar::new(CookieStore::default());
        let url = Url::parse("https://app.example.com/a/page").unwrap();
        let headers = [
            "sid=secret; HttpOnly; Secure; Path=/",
            "csrf=t; Path=/; SameSite=Strict",
            "other=1; Path=/b",
        ]
        .map(HeaderValue::from_static);
        jar.set_cookies(&mut headers.iter(), &url);
        assert_eq!(jar.script_text(&url), "csrf=t");
        let writes = [
            "sid=forged; Path=/; Secure",
            "sid=; Path=/; Max-Age=0",
            "hidden=1; HttpOnly",
            "wide=1; Domain=com",
            "foreign=1; Domain=other.example",
            "__Host-x=1; Path=/",
            "split=1\r\nX: y",
            "tên=giá trị; Path=/",
        ]
        .map(str::to_owned);
        jar.write_from_script(&url, &writes);
        let mut seen: Vec<_> = jar
            .script_text(&url)
            .split("; ")
            .map(str::to_owned)
            .collect();
        seen.sort();
        assert_eq!(seen, ["csrf=t", "tên=giá trị"]);
        let sent = jar.cookies(&url).unwrap();
        let sent = std::str::from_utf8(sent.as_bytes()).unwrap();
        assert!(sent.contains("sid=secret") && sent.contains("giá trị"));
        // The same name on another path is a different cookie.
        jar.write_from_script(&url, &["sid=mine; Path=/a".into()]);
        assert_eq!(jar.script_text(&url).matches("sid=mine").count(), 1);
        assert!(!jar.script_text(&url).contains("secret"));
    }
}
