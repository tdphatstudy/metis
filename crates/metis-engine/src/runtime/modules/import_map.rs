//! Normalize once against the admitted document base. Both loader requests and
//! prefetch hints must observe the same referrer scopes and blocked entries.
use serde_json::{Map, Value};
use std::cmp::Reverse;
use url::Url;

const MAX_MAP_BYTES: usize = 64 * 1024;
const MAX_MAP_ENTRIES: usize = 512;
const MAX_MAP_KEY: usize = 512;
const MAX_ADDRESS: usize = 8192;

type Entries = Vec<(String, Option<String>)>;

#[derive(Default, Debug, PartialEq)]
pub(in crate::runtime) struct ImportMap {
    entries: Entries,
    scopes: Vec<(String, Entries)>,
}

fn address(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str().len() <= MAX_ADDRESS
}

fn relative(name: &str) -> bool {
    name.starts_with("./") || name.starts_with("../") || name.starts_with('/')
}

fn normalize(base: &Url, name: &str) -> Option<String> {
    if name.is_empty() || name.len() > MAX_ADDRESS || name.contains('\\') {
        return None;
    }
    let url = if relative(name) {
        base.join(name).ok()?
    } else if let Ok(url) = Url::parse(name) {
        url
    } else {
        return Some(name.to_owned());
    };
    address(&url).then(|| url.into())
}

fn entries(table: &Map<String, Value>, base: &Url, remaining: &mut usize) -> Entries {
    let mut entries = Vec::new();
    for (key, value) in table {
        if *remaining == 0 {
            break;
        }
        if key.len() > MAX_MAP_KEY {
            continue;
        }
        let Some(key) = normalize(base, key) else {
            continue;
        };
        // Preserve a matching invalid target as a refusal. In particular an
        // inner scope must not inherit a less specific address for this key.
        let target = value
            .as_str()
            .filter(|s| relative(s) || Url::parse(s).is_ok())
            .filter(|s| !s.contains('\\'))
            .and_then(|s| base.join(s).ok())
            .filter(address)
            .filter(|url| key.ends_with('/') == url.as_str().ends_with('/'))
            .map(String::from);
        entries.push((key, target));
        *remaining -= 1;
    }
    entries.sort_by_key(|(key, _)| Reverse(key.len()));
    entries
}

enum Match {
    Absent,
    Blocked,
    Found(String),
}

fn lookup(entries: &Entries, specifier: &str) -> Match {
    for (key, target) in entries {
        let Some(suffix) = specifier.strip_prefix(key) else {
            continue;
        };
        if !suffix.is_empty() && !key.ends_with('/') {
            continue;
        }
        let Some(target) = target else {
            return Match::Blocked;
        };
        if suffix.is_empty() {
            return Match::Found(target.clone());
        }
        let lower = suffix.to_ascii_lowercase();
        if suffix.starts_with('/')
            || lower.contains("%2f")
            || lower.contains("%5c")
            || Url::parse(suffix).is_ok()
        {
            return Match::Blocked;
        }
        let Ok(url) = Url::parse(target).and_then(|base| base.join(suffix)) else {
            return Match::Blocked;
        };
        // URL joining also normalizes percent-encoded dot segments.
        if !address(&url) || !url.as_str().starts_with(target) {
            return Match::Blocked;
        }
        return Match::Found(url.into());
    }
    Match::Absent
}

impl ImportMap {
    pub(in crate::runtime) fn parse(source: &str, base: &Url) -> Result<Self, String> {
        if source.len() > MAX_MAP_BYTES {
            return Err("Import map exceeds the size limit".into());
        }
        let value: Value =
            serde_json::from_str(source).map_err(|_| "Import map is not valid JSON".to_string())?;
        let Some(root) = value.as_object() else {
            return Err("Import map is not an object".into());
        };
        let mut map = Self::default();
        let mut remaining = MAX_MAP_ENTRIES;
        if let Some(imports) = root.get("imports") {
            let table = imports
                .as_object()
                .ok_or("Import map `imports` is not an object")?;
            map.entries = entries(table, base, &mut remaining);
        }
        if let Some(scopes) = root.get("scopes") {
            let table = scopes
                .as_object()
                .ok_or("Import map `scopes` is not an object")?;
            for (scope, imports) in table {
                if remaining == 0 {
                    break;
                }
                let Some(imports) = imports.as_object() else {
                    return Err("Import map scope is not an object".into());
                };
                if scope.len() > MAX_MAP_KEY || scope.contains('\\') {
                    continue;
                }
                let Ok(url) = base.join(scope) else { continue };
                if !address(&url) {
                    continue;
                }
                let items = entries(imports, base, &mut remaining);
                if !items.is_empty() {
                    map.scopes.push((url.into(), items));
                }
            }
            map.scopes.sort_by_key(|(scope, _)| Reverse(scope.len()));
        }
        Ok(map)
    }

    pub(super) fn resolve(&self, importer: &str, name: &str) -> Option<String> {
        let mut url = Url::parse(importer).ok()?;
        url.set_fragment(None);
        let specifier = normalize(&url, name)?;
        let matching = self.scopes.iter().filter(|(prefix, _)| {
            url.as_str() == prefix || (prefix.ends_with('/') && url.as_str().starts_with(prefix))
        });
        for table in matching.map(|(_, table)| table).chain([&self.entries]) {
            match lookup(table, &specifier) {
                Match::Found(target) => return Some(target),
                Match::Blocked => return None,
                Match::Absent => (),
            }
        }
        Url::parse(&specifier)
            .ok()
            .filter(address)
            .map(String::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(json: &str) -> ImportMap {
        ImportMap::parse(
            json,
            &url::Url::parse("https://example.test/app/page").unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn import_maps_resolve_exact_keys_then_the_longest_slash_prefix() {
        let map = map(
            r#"{"imports":{"react":"https://cdn.test/react.js","lodash/":"/vendor/lodash/",
                "lodash/fp/":"https://cdn.test/fp/","rel":"./local.js"}}"#,
        );
        assert_eq!(
            map.resolve("https://example.test/app/page", "react")
                .as_deref(),
            Some("https://cdn.test/react.js")
        );
        assert_eq!(
            map.resolve("https://example.test/app/page", "rel")
                .as_deref(),
            Some("https://example.test/app/local.js")
        );
        assert_eq!(
            map.resolve("https://example.test/app/page", "lodash/map.js")
                .as_deref(),
            Some("https://example.test/vendor/lodash/map.js")
        );
        assert_eq!(
            map.resolve("https://example.test/app/page", "lodash/fp/get.js")
                .as_deref(),
            Some("https://cdn.test/fp/get.js")
        );
        assert_eq!(
            map.resolve("https://example.test/app/page", "reactdom"),
            None
        );
        assert_eq!(
            map.resolve("https://example.test/app/page", "react/jsx"),
            None
        );
        assert_eq!(
            map.resolve("https://example.test/app/page", "unknown"),
            None
        );
    }

    #[test]
    fn scoped_maps_fall_back_per_key_and_normalize_url_like_specifiers() {
        let map = map(r#"{
            "imports":{"pkg":"/default.js","./self.js":"./replacement.js","global":"/global.js"},
            "scopes":{
               "./":{"pkg":"/app.js","root":"/root.js"},
               "./nested/":{"pkg":"./nested.js","root":null,"global":"data:text/javascript,0"},
               "./nested/main.js":{"pkg":"https://cdn.test/special.js"}
            }}"#);
        let get =
            |from: &str, name: &str| map.resolve(&format!("https://example.test/{from}"), name);
        assert_eq!(
            get("app/nested/main.js", "pkg").as_deref(),
            Some("https://cdn.test/special.js")
        );
        assert_eq!(
            get("app/nested/main.js?v", "pkg").as_deref(),
            Some("https://example.test/app/nested.js")
        );
        assert_eq!(get("app/nested/main.js", "root"), None);
        assert_eq!(get("app/nested/main.js", "global"), None);
        assert_eq!(
            get("app/nested/main.js", "../self.js").as_deref(),
            Some("https://example.test/app/replacement.js")
        );
        assert_eq!(
            get("app/main.js", "pkg").as_deref(),
            Some("https://example.test/app.js")
        );
        assert_eq!(
            get("outside.js", "pkg").as_deref(),
            Some("https://example.test/default.js")
        );
        assert_eq!(
            get("app/main.js", "./plain.js").as_deref(),
            Some("https://example.test/app/plain.js")
        );
    }

    #[test]
    fn invalid_and_escaping_mapped_addresses_cannot_fall_through() {
        let map = map(
            r#"{"imports":{"pkg/":"/vendor/","bad":"https://me:password@example.test/path",
            "/blocked":null,"other":"bare","/alias":"/safe.js"}}"#,
        );
        let get = |name: &str| map.resolve("https://example.test/lib/main.js", name);
        for bad in [
            "pkg/../outside",
            "pkg/%2E%2e/outside",
            "pkg/dir%2file",
            "pkg/dir%5Cfile",
            "pkg///cdn.test/script.js",
            r"pkg/..\outside",
            "pkg/https://other.test",
            "bad",
            "other",
            "https://me@example.test/path",
            "https://example.test/blocked",
            "file:///tmp/code",
        ] {
            assert_eq!(get(bad), None, "{bad}");
        }
        assert_eq!(
            get("pkg/lib/../entry.js").as_deref(),
            Some("https://example.test/vendor/entry.js")
        );
        assert_eq!(
            get("../alias").as_deref(),
            Some("https://example.test/safe.js")
        );
    }

    #[test]
    fn import_maps_drop_bad_entries_but_keep_the_rest_and_enforce_limits() {
        let map = map(
            r#"{"imports":{"ok":"https://cdn.test/ok.js","num":5,"file":"file:///etc/passwd",
                "data":"data:text/javascript,1","js":"javascript:alert(1)","":"https://cdn.test/x.js",
                "slash/":"https://cdn.test/no-slash","noslash":"https://cdn.test/dir/"}}"#,
        );
        assert_eq!(
            map.resolve("https://example.test/app/page", "ok")
                .as_deref(),
            Some("https://cdn.test/ok.js")
        );
        for dropped in ["num", "file", "data", "js", "slash/x", "noslash"] {
            assert_eq!(
                map.resolve("https://example.test/app/page", dropped),
                None,
                "{dropped}"
            );
        }
        let base = url::Url::parse("https://example.test/").unwrap();
        assert!(ImportMap::parse("not json", &base).is_err());
        assert!(ImportMap::parse(r#"{"imports":[]}"#, &base).is_err());
        assert_eq!(
            ImportMap::parse(r#"{"scopes":{}}"#, &base).unwrap(),
            ImportMap::default()
        );
        let huge = format!(
            r#"{{"imports":{{"k":"https://a.test/{}"}}}}"#,
            "x".repeat(MAX_MAP_BYTES)
        );
        assert!(ImportMap::parse(&huge, &base).is_err());
        let many: String = (0..MAX_MAP_ENTRIES + 50)
            .map(|n| format!(r#""k{n}":"https://a.test/{n}.js""#))
            .collect::<Vec<_>>()
            .join(",");
        let capped = ImportMap::parse(&format!(r#"{{"imports":{{{many}}}}}"#), &base).unwrap();
        assert_eq!(capped.entries.len(), MAX_MAP_ENTRIES);
        let scoped = ImportMap::parse(
            &format!(r#"{{"imports":{{"a":"/a"}},"scopes":{{"/":{{{many}}}}}}}"#),
            &base,
        )
        .unwrap();
        assert_eq!(scoped.scopes[0].1.len(), MAX_MAP_ENTRIES - 1);
        for invalid in ["[]", r#"{"scopes":[]}"#, r#"{"scopes":{"./":null}}"#] {
            assert!(ImportMap::parse(invalid, &base).is_err());
        }
    }
}
