//! ES module graph shared between the QuickJS module loader and the broker request queue.
//!
//! The worker never performs I/O. `Module::declare` resolves static imports at declare time, so a
//! missing import makes the declare fail and records the address it needed. The session then asks
//! the broker for that address (under the same CSP, CORS and byte-budget checks as any script),
//! stores the source, and declares the entry again. Modules already declared stay registered, so a
//! retry only re-declares the entry. Every limit below is a hard ceiling, not a hint.
use crate::protocol::{
    ScriptHttpRequest, ScriptLoad, MODULE_HTTP_LAST_ID, MODULE_LOADS_PER_DOCUMENT, SCRIPT_HTTP_IDS,
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
};

/// A module source this large is never kept: it must also fit the broker's script budget.
const MAX_HINT_SCAN: usize = 4 * 1024 * 1024;
const MAX_HINTS_PER_SOURCE: usize = 64;

/// State the QuickJS loader reads and writes while the VM is running.
#[derive(Default)]
pub(super) struct Shared {
    /// Absolute address to source, for prefetched scripts and loaded modules.
    pub sources: RefCell<HashMap<String, String>>,
    /// Addresses the loader asked for that it did not have, most recent last.
    pub missing: RefCell<Vec<String>>,
    /// Addresses the broker refused or failed to deliver; imports of them fail for good.
    pub failed: RefCell<HashSet<String>>,
    /// False while the embedded parser modules are declared, which import each other by name.
    pub armed: Cell<bool>,
    /// The page's import map, empty when it has none.
    pub map: RefCell<ImportMap>,
}

/// The import map is read from the document before any script runs and never changes afterwards.
const MAX_MAP_BYTES: usize = 64 * 1024;
const MAX_MAP_ENTRIES: usize = 512;
const MAX_MAP_KEY: usize = 512;

/// `imports` of a page's `<script type=importmap>`, longest key first. `scopes` and nested maps are
/// not supported: a bare specifier is looked up in the top-level table only.
#[derive(Default, Debug, PartialEq)]
pub(super) struct ImportMap {
    entries: Vec<(String, String)>,
}

impl ImportMap {
    /// Entries that are not strings, resolve to something other than http(s), or break the
    /// trailing-slash pairing rule are dropped; one bad entry never discards the others.
    pub fn parse(source: &str, base: &url::Url) -> Result<Self, String> {
        if source.len() > MAX_MAP_BYTES {
            return Err("Import map exceeds the size limit".into());
        }
        let value: serde_json::Value =
            serde_json::from_str(source).map_err(|_| "Import map is not valid JSON".to_string())?;
        let Some(imports) = value.as_object().and_then(|o| o.get("imports")) else {
            return Ok(Self::default());
        };
        let Some(imports) = imports.as_object() else {
            return Err("Import map `imports` is not an object".into());
        };
        let mut entries = Vec::new();
        for (key, target) in imports {
            if entries.len() >= MAX_MAP_ENTRIES {
                break;
            }
            let Some(target) = target.as_str() else {
                continue;
            };
            if key.is_empty() || key.len() > MAX_MAP_KEY {
                continue;
            }
            let Ok(resolved) = base.join(target) else {
                continue;
            };
            if !matches!(resolved.scheme(), "http" | "https")
                || key.ends_with('/') != resolved.as_str().ends_with('/')
            {
                continue;
            }
            entries.push((key.clone(), resolved.to_string()));
        }
        entries.sort_by_key(|(key, _)| std::cmp::Reverse(key.len()));
        Ok(Self { entries })
    }

    /// An exact key wins; otherwise the longest `prefix/` key that the specifier starts with.
    pub fn lookup(&self, specifier: &str) -> Option<String> {
        if let Some((_, target)) = self.entries.iter().find(|(key, _)| key == specifier) {
            return Some(target.clone());
        }
        self.entries
            .iter()
            .find(|(key, _)| key.ends_with('/') && specifier.starts_with(key.as_str()))
            .map(|(key, target)| format!("{target}{}", &specifier[key.len()..]))
    }
}

impl Shared {
    /// The one place a specifier becomes an address: relative ones against the importing module,
    /// absolute ones as written, bare ones through the import map. Anything else is refused.
    pub fn resolve(&self, base: &str, name: &str) -> Option<String> {
        let relative = name.starts_with("./") || name.starts_with("../") || name.starts_with('/');
        let resolved = if relative {
            url::Url::parse(base).and_then(|base| base.join(name)).ok()
        } else if let Ok(absolute) = url::Url::parse(name) {
            Some(absolute)
        } else {
            self.map
                .borrow()
                .lookup(name)
                .and_then(|target| url::Url::parse(&target).ok())
        };
        resolved
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .map(|mut url| {
                url.set_fragment(None);
                url.to_string()
            })
    }
}

/// An entry module waiting for one address before it can be declared again.
pub(super) struct Waiting {
    pub name: String,
    pub source: String,
    pub label: usize,
    pub needs: String,
}

pub(super) struct Graph {
    pub shared: Rc<Shared>,
    queue: VecDeque<String>,
    /// Addresses that are queued, in flight, loaded or failed, so each is requested once.
    known: HashSet<String>,
    in_flight: HashMap<u32, String>,
    requested: usize,
    next_id: u32,
    pub waiting: Vec<Waiting>,
}

impl Graph {
    pub fn new(shared: Rc<Shared>) -> Self {
        let known = shared.sources.borrow().keys().cloned().collect();
        Self {
            shared,
            queue: VecDeque::new(),
            known,
            in_flight: HashMap::new(),
            requested: 0,
            next_id: SCRIPT_HTTP_IDS + 1,
            waiting: Vec::new(),
        }
    }

    /// Ask for an address the loader missed. Returns false when the per-document cap is spent.
    pub fn want(&mut self, address: String) -> bool {
        if self.known.contains(&address) {
            return true;
        }
        if self.requested >= MODULE_LOADS_PER_DOCUMENT || self.next_id > MODULE_HTTP_LAST_ID {
            self.shared.failed.borrow_mut().insert(address);
            return false;
        }
        self.requested += 1;
        self.known.insert(address.clone());
        self.queue.push_back(address);
        true
    }

    /// Prefetch the literal specifiers a source mentions so siblings load in parallel rounds.
    /// This is only a hint: a wrong guess costs one request, and correctness comes from the
    /// retry loop, which only ever fetches what the loader actually needed.
    pub fn hint(&mut self, own_address: &str, source: &str) {
        for specifier in import_literals(source) {
            if let Some(address) = self.shared.resolve(own_address, &specifier) {
                if !self.want(address) {
                    break;
                }
            }
        }
    }

    pub fn next_request(&mut self) -> Option<ScriptHttpRequest> {
        let address = self.queue.pop_front()?;
        let id = self.next_id;
        self.next_id += 1;
        self.in_flight.insert(id, address.clone());
        Some(ScriptHttpRequest {
            id,
            method: "GET".into(),
            target: address,
            base: None,
            headers: Default::default(),
            body: None,
            timeout_ms: 0,
            interactive: false,
            binary: false,
            // Module requests are CORS-mode: a cross-origin module must opt in.
            allow_cors: true,
            omit_credentials: false,
            script: Some(ScriptLoad {
                nonce: None,
                integrity: None,
                allow_embedding: false,
                module: true,
            }),
            media_probe: false,
        })
    }

    /// The address a module request id was for, if it was one of ours.
    pub fn finish(&mut self, id: u32) -> Option<String> {
        self.in_flight.remove(&id)
    }

    /// Requests are still to be made or answered, or a waiting entry can run again.
    pub fn busy(&self) -> bool {
        !self.queue.is_empty()
            || !self.in_flight.is_empty()
            || self.waiting.iter().any(|entry| self.ready(entry))
    }

    pub fn ready(&self, entry: &Waiting) -> bool {
        self.shared.sources.borrow().contains_key(&entry.needs)
            || self.shared.failed.borrow().contains(&entry.needs)
    }
}

/// String literals that follow `from`, `import` or `import(`: `import a from "./x.js"`,
/// `export * from './y.js'`, `import "./z.js"`, `import("./w.js")`. Comments and strings are not
/// parsed, so this can over-report; callers treat every result as a hint only.
fn import_literals(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let bytes = &bytes[..bytes.len().min(MAX_HINT_SCAN)];
    let mut found: Vec<String> = Vec::new();
    let mut at = 0;
    while at < bytes.len() && found.len() < MAX_HINTS_PER_SOURCE {
        let rest = &bytes[at..];
        let keyword = if rest.starts_with(b"from") {
            4
        } else if rest.starts_with(b"import") {
            6
        } else {
            at += 1;
            continue;
        };
        // A keyword inside a longer identifier is not one.
        let boundary = at == 0
            || !(bytes[at - 1].is_ascii_alphanumeric()
                || matches!(bytes[at - 1], b'_' | b'$' | b'.'));
        at += keyword;
        if !boundary {
            continue;
        }
        let mut cursor = at;
        while cursor < bytes.len() && matches!(bytes[cursor], b' ' | b'\t' | b'\n' | b'\r' | b'(') {
            cursor += 1;
        }
        let Some(&quote) = bytes.get(cursor) else {
            break;
        };
        if quote != b'"' && quote != b'\'' && quote != b'`' {
            continue;
        }
        let start = cursor + 1;
        let end = bytes[start..]
            .iter()
            .take(2049)
            .position(|&b| b == quote || b == b'\n' || b == b'\\');
        if let Some(length) = end.filter(|&i| bytes[start + i] == quote) {
            if let Ok(text) = std::str::from_utf8(&bytes[start..start + length]) {
                if !text.is_empty() && !found.iter().any(|f| f == text) {
                    found.push(text.to_owned());
                }
            }
            at = start + length + 1;
        }
    }
    found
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
            map.lookup("react").as_deref(),
            Some("https://cdn.test/react.js")
        );
        assert_eq!(
            map.lookup("rel").as_deref(),
            Some("https://example.test/app/local.js")
        );
        assert_eq!(
            map.lookup("lodash/map.js").as_deref(),
            Some("https://example.test/vendor/lodash/map.js")
        );
        assert_eq!(
            map.lookup("lodash/fp/get.js").as_deref(),
            Some("https://cdn.test/fp/get.js")
        );
        assert_eq!(map.lookup("reactdom"), None);
        assert_eq!(map.lookup("react/jsx"), None);
        assert_eq!(map.lookup("unknown"), None);
    }

    #[test]
    fn import_maps_drop_bad_entries_but_keep_the_rest_and_enforce_limits() {
        let map = map(
            r#"{"imports":{"ok":"https://cdn.test/ok.js","num":5,"file":"file:///etc/passwd",
                "data":"data:text/javascript,1","js":"javascript:alert(1)","":"https://cdn.test/x.js",
                "slash/":"https://cdn.test/no-slash","noslash":"https://cdn.test/dir/"}}"#,
        );
        assert_eq!(map.lookup("ok").as_deref(), Some("https://cdn.test/ok.js"));
        for dropped in ["num", "file", "data", "js", "slash/x", "noslash"] {
            assert_eq!(map.lookup(dropped), None, "{dropped}");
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
    }

    #[test]
    fn literal_scan_finds_static_and_dynamic_specifiers_and_skips_identifiers() {
        let found = import_literals(
            "import a from './a.js'; export * from \"../b.js\"; import './c.js'; \
             const x = import('./d.js'); const platform = 'from.js'; obj.import('./e.js'); \
             import{f}from\"./f.js\";",
        );
        assert_eq!(found, ["./a.js", "../b.js", "./c.js", "./d.js", "./f.js"]);
    }

    #[test]
    fn hints_resolve_against_the_importer_and_ignore_bare_and_non_http_specifiers() {
        let mut graph = Graph::new(Rc::new(Shared::default()));
        graph.hint(
            "https://example.test/app/main.js",
            "import './x.js'; import 'bare'; import 'data:text/javascript,1'; import '/root.js';",
        );
        let mut asked = Vec::new();
        while let Some(request) = graph.next_request() {
            asked.push(request.target);
        }
        assert_eq!(
            asked,
            [
                "https://example.test/app/x.js",
                "https://example.test/root.js"
            ]
        );
    }

    #[test]
    fn module_requests_use_their_own_ids_and_stop_at_the_per_document_cap() {
        let mut graph = Graph::new(Rc::new(Shared::default()));
        for n in 0..MODULE_LOADS_PER_DOCUMENT + 10 {
            graph.want(format!("https://example.test/{n}.js"));
        }
        let mut ids = Vec::new();
        while let Some(request) = graph.next_request() {
            request.validate().unwrap();
            ids.push(request.id);
        }
        assert_eq!(ids.len(), MODULE_LOADS_PER_DOCUMENT);
        assert_eq!(ids[0], SCRIPT_HTTP_IDS + 1);
        assert_eq!(*ids.last().unwrap(), MODULE_HTTP_LAST_ID);
        assert_eq!(graph.shared.failed.borrow().len(), 10);
    }
}
