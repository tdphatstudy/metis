//! Broker-side persistent cache for document subresources (stylesheets and
//! classic scripts). The sandboxed worker never sees the disk; every entry is
//! revalidated against the document's byte limits, MIME and integrity checks
//! exactly like a network response, and any unreadable or inconsistent file is
//! treated as a miss (fail closed to the network).
//!
//! Entries are partitioned by the document origin so one site cannot learn
//! what another site loaded, and responses that are `private`, `no-store` or
//! vary on cookies are never stored.
use std::path::{Path, PathBuf};

const MAGIC: &str = "METIS-RC1";
/// Total on-disk budget; the oldest entries are evicted first.
const TOTAL_LIMIT: u64 = 256 * 1024 * 1024;
const MAX_FRESHNESS: u64 = 365 * 24 * 3600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    pub mime: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    /// Unix seconds until which the entry may be served without revalidation.
    pub fresh_until: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub meta: Meta,
    pub body: String,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Lookup {
    Fresh(Entry),
    /// Expired but carrying a validator, so a conditional request may reuse it.
    Stale(Entry),
    Miss,
}
#[derive(Clone)]
pub struct Cache {
    dir: PathBuf,
}
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
/// Decides whether a response may be stored and until when it is fresh.
pub fn policy(headers: &reqwest::header::HeaderMap, now: u64) -> Option<Meta> {
    let text = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty() && !v.contains(['\n', '\r']))
    };
    let control = text("cache-control")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut max_age = None;
    let mut no_cache = false;
    let mut immutable = false;
    for directive in control.split(',').map(str::trim) {
        match directive {
            "no-store" | "private" => return None,
            "no-cache" => no_cache = true,
            "immutable" => immutable = true,
            _ => {
                if let Some(value) = directive.strip_prefix("max-age=") {
                    max_age = value.trim_matches('"').parse::<u64>().ok();
                }
            }
        }
    }
    if let Some(vary) = text("vary") {
        let vary = vary.to_ascii_lowercase();
        if vary
            .split(',')
            .map(str::trim)
            .any(|v| v == "*" || v == "cookie" || v == "authorization")
        {
            return None;
        }
    }
    let etag = text("etag");
    let last_modified = text("last-modified");
    let lifetime = if no_cache {
        0
    } else if let Some(age) = max_age {
        age.min(MAX_FRESHNESS)
    } else if immutable {
        24 * 3600
    } else {
        0
    };
    let lifetime =
        lifetime.saturating_sub(text("age").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0));
    // Without freshness or a validator the entry could never be reused.
    if lifetime == 0 && etag.is_none() && last_modified.is_none() {
        return None;
    }
    Some(Meta {
        mime: text("content-type")
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_string(),
        etag,
        last_modified,
        fresh_until: now + lifetime,
    })
}
fn fingerprint(text: &str) -> String {
    // Two independent FNV-1a lanes; the full key is also stored in the file,
    // so a collision can only cause a miss, never a wrong body.
    let (mut a, mut b) = (0xcbf29ce484222325u64, 0x84222325cbf29ce4u64);
    for byte in text.bytes() {
        a = (a ^ byte as u64).wrapping_mul(0x100000001b3);
        b = (b ^ byte as u64).wrapping_mul(0x1000193).rotate_left(5);
    }
    format!("{a:016x}{b:016x}")
}
impl Cache {
    pub fn open(profile: &Path) -> Self {
        Self {
            dir: profile.join("resource-cache"),
        }
    }
    fn key(partition: &str, url: &str) -> String {
        format!("{partition}\n{url}")
    }
    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{}.rc", fingerprint(key)))
    }
    pub fn lookup(&self, partition: &str, url: &str, now: u64) -> Lookup {
        let key = Self::key(partition, url);
        let Some(entry) = self.read(&key) else {
            return Lookup::Miss;
        };
        if now < entry.meta.fresh_until {
            Lookup::Fresh(entry)
        } else if entry.meta.etag.is_some() || entry.meta.last_modified.is_some() {
            Lookup::Stale(entry)
        } else {
            Lookup::Miss
        }
    }
    fn read(&self, key: &str) -> Option<Entry> {
        let data = std::fs::read(self.path(key)).ok()?;
        let mut rest = &data[..];
        let mut line = || -> Option<String> {
            let end = rest.iter().position(|&b| b == b'\n')?;
            let text = std::str::from_utf8(&rest[..end]).ok()?.to_string();
            rest = &rest[end + 1..];
            Some(text)
        };
        if line()? != MAGIC {
            return None;
        }
        // The key spans two lines (partition, url).
        let stored_key = format!("{}\n{}", line()?, line()?);
        if stored_key != key {
            return None;
        }
        let mime = line()?;
        let etag = Some(line()?).filter(|v| !v.is_empty());
        let last_modified = Some(line()?).filter(|v| !v.is_empty());
        let fresh_until = line()?.parse().ok()?;
        let length: usize = line()?.parse().ok()?;
        if rest.len() != length {
            return None;
        }
        Some(Entry {
            meta: Meta {
                mime,
                etag,
                last_modified,
                fresh_until,
            },
            body: String::from_utf8(rest.to_vec()).ok()?,
        })
    }
    pub fn store(&self, partition: &str, url: &str, meta: &Meta, body: &str) {
        let key = Self::key(partition, url);
        let mut data = format!(
            "{MAGIC}\n{key}\n{}\n{}\n{}\n{}\n{}\n",
            meta.mime,
            meta.etag.as_deref().unwrap_or(""),
            meta.last_modified.as_deref().unwrap_or(""),
            meta.fresh_until,
            body.len()
        )
        .into_bytes();
        data.extend_from_slice(body.as_bytes());
        if data.len() as u64 > TOTAL_LIMIT / 8 || std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let path = self.path(&key);
        // Write-then-rename so a crash never leaves a half-written entry visible.
        let temporary = path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&temporary, &data).is_err() || std::fs::rename(&temporary, &path).is_err()
        {
            let _ = std::fs::remove_file(&temporary);
            return;
        }
        self.prune();
    }
    /// A 304 response renews freshness (and validators) of an existing entry.
    pub fn refresh(&self, partition: &str, url: &str, meta: &Meta, body: &str) {
        self.store(partition, url, meta, body);
    }
    fn prune(&self) {
        let Ok(read) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<_> = read
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), e.path()))
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        if total <= TOTAL_LIMIT {
            return;
        }
        files.sort();
        for (_, size, path) in files {
            if total <= TOTAL_LIMIT * 3 / 4 {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total -= size;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (k, v) in pairs {
            map.insert(
                HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        map
    }
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("metis-rc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn meta(until: u64, etag: Option<&str>) -> Meta {
        Meta {
            mime: "text/css".into(),
            etag: etag.map(Into::into),
            last_modified: None,
            fresh_until: until,
        }
    }
    #[test]
    fn policy_honors_cache_control_and_refuses_private_responses() {
        let ok = policy(
            &headers(&[
                ("cache-control", "public, max-age=3600"),
                ("content-type", "text/css; charset=utf-8"),
            ]),
            1000,
        )
        .unwrap();
        assert_eq!((ok.fresh_until, ok.mime.as_str()), (4600, "text/css"));
        for refused in ["no-store", "private, max-age=60", "max-age=60, private"] {
            assert!(policy(&headers(&[("cache-control", refused)]), 0).is_none());
        }
        assert!(policy(
            &headers(&[
                ("cache-control", "max-age=60"),
                ("vary", "Accept-Encoding, Cookie")
            ]),
            0
        )
        .is_none());
        // Nothing to reuse: no lifetime and no validator.
        assert!(policy(&headers(&[]), 0).is_none());
        // no-cache is storable only because it can be revalidated.
        let revalidate = policy(
            &headers(&[("cache-control", "no-cache"), ("etag", "\"a\"")]),
            50,
        )
        .unwrap();
        assert_eq!(revalidate.fresh_until, 50);
        let aged = policy(
            &headers(&[("cache-control", "max-age=100"), ("age", "40")]),
            0,
        )
        .unwrap();
        assert_eq!(aged.fresh_until, 60);
    }
    #[test]
    fn entries_round_trip_and_expire_into_stale_or_miss() {
        let dir = scratch("roundtrip");
        let cache = Cache::open(&dir);
        cache.store(
            "https://a.test",
            "https://a.test/x.css",
            &meta(100, Some("\"v1\"")),
            "body{}\n",
        );
        assert!(matches!(
            cache.lookup("https://a.test", "https://a.test/x.css", 99),
            Lookup::Fresh(e) if e.body == "body{}\n" && e.meta.etag.as_deref() == Some("\"v1\"")
        ));
        assert!(matches!(
            cache.lookup("https://a.test", "https://a.test/x.css", 100),
            Lookup::Stale(_)
        ));
        cache.store(
            "https://a.test",
            "https://a.test/y.css",
            &meta(100, None),
            "a",
        );
        assert_eq!(
            cache.lookup("https://a.test", "https://a.test/y.css", 200),
            Lookup::Miss
        );
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn entries_are_partitioned_by_document_origin() {
        let dir = scratch("partition");
        let cache = Cache::open(&dir);
        cache.store(
            "https://a.test",
            "https://cdn.test/lib.js",
            &meta(100, None),
            "x",
        );
        assert_eq!(
            cache.lookup("https://b.test", "https://cdn.test/lib.js", 0),
            Lookup::Miss
        );
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn corrupt_truncated_or_foreign_files_fail_closed_to_a_miss() {
        let dir = scratch("corrupt");
        let cache = Cache::open(&dir);
        cache.store("o", "u", &meta(100, None), "hello world");
        let path = cache.path(&Cache::key("o", "u"));
        let good = std::fs::read(&path).unwrap();
        std::fs::write(&path, &good[..good.len() - 3]).unwrap();
        assert_eq!(cache.lookup("o", "u", 0), Lookup::Miss);
        std::fs::write(&path, b"garbage").unwrap();
        assert_eq!(cache.lookup("o", "u", 0), Lookup::Miss);
        // A file stored under another key (hash collision) is not served.
        cache.store("o", "other", &meta(100, None), "evil");
        let other = std::fs::read(cache.path(&Cache::key("o", "other"))).unwrap();
        std::fs::write(&path, other).unwrap();
        assert_eq!(cache.lookup("o", "u", 0), Lookup::Miss);
        let _ = std::fs::remove_dir_all(dir);
    }
}
