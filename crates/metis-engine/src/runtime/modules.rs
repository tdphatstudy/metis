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
    /// Classic scripts retain synthetic filenames in stack traces. Dynamic
    /// imports still resolve relative to their actual script or document.
    pub script_bases: RefCell<HashMap<String, String>>,
    /// The broker has already resolved this import. A second pass through the
    /// URL map here could select a different module or start an import cycle.
    resuming: Cell<bool>,
    /// Addresses QuickJS already has a module for.
    pub declared: RefCell<HashSet<String>>,
    /// Above zero while a module is being declared. Its static imports must link at once, unlike
    /// `import()`, whose promise can wait for the broker.
    declaring: Cell<u32>,
    /// `import()` calls seen by the resolver and not yet picked up by the session.
    dynamic: RefCell<Vec<(u32, String)>>,
    dynamic_calls: Cell<u32>,
    data_modules: Cell<usize>,
    /// Asked before a `data:` address runs; the broker asks its own for everything it loads.
    pub policy: RefCell<Option<crate::csp::Policy>>,
    /// What a script's imports inherit from it, by the name the VM knows the script under.
    pub grants: RefCell<HashMap<String, Grant>>,
}

/// The standing of a script under the page's policy, which its imports share.
#[derive(Clone, Default)]
pub(super) struct Grant {
    pub nonce: Option<String>,
    /// It was written in the page, or is a static import of one that was.
    pub parser_inserted: bool,
}

const MAX_GRANTS: usize = 4096;
const MAX_DATA_MODULES: usize = 64;
const MAX_DATA_ADDRESS: usize = 256 * 1024;

/// Whether an address holds its own content, so that nothing is asked of the network.
pub(crate) fn is_data_address(address: &str) -> bool {
    let scheme = address.trim_start().as_bytes().get(..5);
    scheme.is_some_and(|scheme| scheme.eq_ignore_ascii_case(b"data:"))
}

/// The script a `data:` address holds, if it says it is one.
pub(super) fn data_script(address: &str) -> Option<String> {
    use base64::Engine as _;
    let address = address.trim().split('#').next()?;
    if address.len() > MAX_DATA_ADDRESS {
        return None;
    }
    let rest = address.get(5..)?;
    let (kind, body) = rest.split_once(',')?;
    let (kind, encoded) = match kind.rsplit_once(';') {
        Some((kind, last)) if last.trim().eq_ignore_ascii_case("base64") => (kind, true),
        _ => (kind, false),
    };
    let kind = kind.split(';').next()?.trim().to_ascii_lowercase();
    if !crate::html_tree::javascript_type(&kind) {
        return None;
    }
    let mut bytes = Vec::with_capacity(body.len());
    let mut left = body.as_bytes();
    while let Some((&first, rest)) = left.split_first() {
        let hex = |at: usize| rest.get(at).and_then(|b| (*b as char).to_digit(16));
        if let (b'%', Some(high), Some(low)) = (first, hex(0), hex(1)) {
            bytes.push((high * 16 + low) as u8);
            left = &rest[2..];
        } else {
            bytes.push(first);
            left = rest;
        }
    }
    if encoded {
        bytes.retain(|b| !b.is_ascii_whitespace());
        bytes = base64::engine::general_purpose::STANDARD_NO_PAD
            .decode(
                bytes
                    .strip_suffix(b"==")
                    .or(bytes.strip_suffix(b"="))
                    .unwrap_or(&bytes),
            )
            .ok()?;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Every pending `import()` costs one tiny module in the VM, so a page cannot create them forever.
const MAX_DYNAMIC_IMPORTS: u32 = 1024;
const STUB_MARK: &str = "#metis-import-";
/// Its namespace is a thenable: the promise of `import()` adopts it and settles with the real
/// module's namespace once the session has loaded that module.
const STUB_SOURCE: &str = "export const {then} = import.meta;";

/// The page-side half of pending imports. Kept as runtime user data, which rquickjs drops before
/// the runtime, so page scripts never see it as a global.
pub(super) struct ImportBridge<'js>(pub rquickjs::Function<'js>);
// SAFETY: the only `'js` value is a Function, and `Changed` is the same type with its lifetime replaced.
unsafe impl<'js> rquickjs::JsLifetime<'js> for ImportBridge<'js> {
    type Changed<'to> = ImportBridge<'to>;
}

mod import_map;
pub(super) use import_map::ImportMap;

impl Shared {
    /// The name QuickJS should load for an import. A dynamic import of a module that is not in the
    /// VM yet gets a stub, because the loader is synchronous and cannot wait for the broker.
    pub fn name_for_import(&self, address: String) -> String {
        if self.declaring.get() > 0
            || self.declared.borrow().contains(&address)
            || self.failed.borrow().contains(&address)
            || self.dynamic_calls.get() >= MAX_DYNAMIC_IMPORTS
        {
            return address;
        }
        let id = self.dynamic_calls.get() + 1;
        self.dynamic_calls.set(id);
        let stub = format!("{address}{STUB_MARK}{id}");
        self.dynamic.borrow_mut().push((id, address));
        stub
    }

    /// Declare a module under its address. Fails without registering it when a static import is
    /// missing, which the loader records in `missing`.
    pub fn declare<'js>(
        &self,
        ctx: &rquickjs::Ctx<'js>,
        name: &str,
        source: &str,
    ) -> rquickjs::Result<rquickjs::Module<'js, rquickjs::module::Declared>> {
        self.declaring.set(self.declaring.get() + 1);
        let module = rquickjs::Module::declare(ctx.clone(), name, source.as_bytes().to_vec());
        self.declaring.set(self.declaring.get() - 1);
        let module = module?;
        let address = name.split('#').next().unwrap_or(name);
        module.meta()?.set("url", address)?;
        self.declared.borrow_mut().insert(name.to_owned());
        Ok(module)
    }

    pub fn load<'js>(
        &self,
        ctx: &rquickjs::Ctx<'js>,
        name: &str,
    ) -> rquickjs::Result<rquickjs::Module<'js, rquickjs::module::Declared>> {
        if let Some((_, id)) = name.rsplit_once(STUB_MARK) {
            let id: u32 = id.parse().map_err(|_| rquickjs::Error::new_loading(name))?;
            let then: rquickjs::Function = ctx
                .userdata::<ImportBridge>()
                .ok_or_else(|| rquickjs::Error::new_loading(name))?
                .0
                .call((id,))?;
            let module = rquickjs::Module::declare(ctx.clone(), name, STUB_SOURCE)?;
            module.meta()?.set("then", then)?;
            return Ok(module);
        }
        let source = self.sources.borrow().get(name).cloned();
        if let Some(source) = source {
            return self.declare(ctx, name, &source);
        }
        if !self.failed.borrow().contains(name) {
            self.missing.borrow_mut().push(name.to_owned());
        }
        Err(rquickjs::Error::new_loading(name))
    }

    pub fn resume_import<'js>(
        &self,
        ctx: &rquickjs::Ctx<'js>,
        address: &str,
    ) -> rquickjs::Result<rquickjs::Promise<'js>> {
        self.resuming.set(true);
        let result = rquickjs::Module::import(ctx, address);
        self.resuming.set(false);
        result
    }

    /// Static imports, dynamic imports and prefetch hints share this resolver.
    pub fn resolve(&self, base: &str, name: &str) -> Option<String> {
        if base.is_empty() && self.resuming.get() && self.declared.borrow().contains(name) {
            return Some(name.to_owned());
        }
        self.resolve_as(base, name, self.declaring.get() == 0)
    }
    /// `called` tells an `import()` from an `import` declaration.
    fn resolve_as(&self, base: &str, name: &str, called: bool) -> Option<String> {
        let mut grant = self.grants.borrow().get(base).cloned().unwrap_or_default();
        grant.parser_inserted &= !called;
        let address = if name
            .get(..5)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"))
        {
            self.data_module(name, &grant)?
        } else {
            self.resolve_address(base, name)?
        };
        let mut grants = self.grants.borrow_mut();
        if grants.len() < MAX_GRANTS {
            grants.entry(address.clone()).or_insert(grant);
        }
        Some(address)
    }
    fn resolve_address(&self, base: &str, name: &str) -> Option<String> {
        let bases = self.script_bases.borrow();
        let importer = bases.get(base).map_or(base, String::as_str);
        let target = self.map.borrow().resolve(importer, name)?;
        Some(target.split('#').next()?.to_owned())
    }
}

impl Shared {
    /// A module written into its own address needs no request, only the policy's leave.
    fn data_module(&self, name: &str, grant: &Grant) -> Option<String> {
        let address = name.split('#').next()?;
        let url = url::Url::parse(address).ok()?;
        let nonce = grant.nonce.as_deref();
        let admitted = self.policy.borrow().as_ref().is_some_and(|policy| {
            if grant.parser_inserted {
                policy.resource(&url, true, nonce)
            } else {
                policy.added_script(&url, nonce, None)
            }
        });
        if !admitted {
            return None;
        }
        if self.sources.borrow().contains_key(address) {
            return Some(address.to_owned());
        }
        if address.len() > MAX_DATA_ADDRESS || self.data_modules.get() >= MAX_DATA_MODULES {
            return None;
        }
        let source = data_script(address)?;
        self.data_modules.set(self.data_modules.get() + 1);
        self.sources.borrow_mut().insert(address.to_owned(), source);
        Some(address.to_owned())
    }
}

/// A `<script type=module src>` that a script added to the page.
#[derive(serde::Deserialize)]
pub(super) struct ModuleScript {
    pub id: u32,
    pub address: String,
    pub nonce: Option<String>,
    pub integrity: Option<String>,
}

/// An entry module waiting for one address before it can be declared again.
pub(super) struct Waiting {
    pub name: String,
    pub source: String,
    pub label: usize,
    pub needs: String,
}

/// An `import()` whose module, or one of its static imports, has not arrived.
pub(super) struct PendingImport {
    pub id: u32,
    /// A `<script type=module>` that a script added, rather than a call.
    pub element: bool,
    pub address: String,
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
    pub imports: Vec<PendingImport>,
    /// The integrity value of the element that asked for an address.
    claims: HashMap<String, String>,
    /// A module was turned away for being one too many.
    pub capped: bool,
    /// The page's warnings say so.
    pub told: bool,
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
            imports: Vec::new(),
            claims: HashMap::new(),
            capped: false,
            told: false,
        }
    }

    /// Ask for an address the loader missed. Returns false when the per-document cap is spent.
    pub fn want(&mut self, address: String) -> bool {
        if self.known.contains(&address) || self.shared.sources.borrow().contains_key(&address) {
            return true;
        }
        if address.starts_with("data:") {
            self.shared.failed.borrow_mut().insert(address);
            return false;
        }
        if self.requested >= MODULE_LOADS_PER_DOCUMENT || self.next_id > MODULE_HTTP_LAST_ID {
            self.shared.failed.borrow_mut().insert(address);
            self.capped = true;
            return false;
        }
        self.requested += 1;
        self.known.insert(address.clone());
        self.queue.push_back(address);
        true
    }

    /// Request the modules that `import()` calls made since the last look are waiting for.
    pub fn collect_imports(&mut self) {
        let calls = std::mem::take(&mut *self.shared.dynamic.borrow_mut());
        for (id, address) in calls {
            self.want(address.clone());
            self.imports.push(PendingImport {
                id,
                element: false,
                needs: address.clone(),
                address,
            });
        }
    }

    /// Load and run a module script that was added to the page.
    pub fn add_script(&mut self, script: ModuleScript) {
        let mut address = script.address;
        if let Some(end) = address.find('#') {
            address.truncate(end);
        }
        let known = self.known.contains(&address);
        if known && script.integrity.is_some() {
            // It arrived without that check, and cannot be checked any more.
            address = format!("{address}#integrity-not-checked");
            self.shared.failed.borrow_mut().insert(address.clone());
            self.known.insert(address.clone());
        } else if !known {
            self.shared.grants.borrow_mut().insert(
                address.clone(),
                Grant {
                    nonce: script.nonce,
                    parser_inserted: false,
                },
            );
            if let Some(integrity) = script.integrity {
                self.claims.insert(address.clone(), integrity);
            }
        }
        let source = self.shared.sources.borrow().get(&address).cloned();
        if let Some(source) = source {
            self.hint(&address, &source);
        }
        self.want(address.clone());
        self.imports.push(PendingImport {
            id: script.id,
            element: true,
            needs: address.clone(),
            address,
        });
    }

    /// Prefetch the literal specifiers a source mentions so siblings load in parallel rounds.
    /// This is only a hint: a wrong guess costs one request, and correctness comes from the
    /// retry loop, which only ever fetches what the loader actually needed.
    pub fn hint(&mut self, own_address: &str, source: &str) {
        for specifier in import_literals(source) {
            if let Some(address) = self.shared.resolve_as(own_address, &specifier, false) {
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
        let integrity = self.claims.remove(&address);
        let grant = self
            .shared
            .grants
            .borrow()
            .get(&address)
            .cloned()
            .unwrap_or_default();
        Some(ScriptHttpRequest {
            id,
            method: "GET".into(),
            target: address,
            base: None,
            document_url: None,
            headers: Default::default(),
            body: None,
            body_is_base64: false,
            timeout_ms: 0,
            interactive: false,
            binary: false,
            // Module requests are CORS-mode: a cross-origin module must opt in.
            allow_cors: true,
            omit_credentials: false,
            include_credentials: false,
            script: Some(ScriptLoad {
                nonce: grant.nonce,
                integrity,
                allow_embedding: false,
                module: true,
                parser_inserted: grant.parser_inserted,
            }),
            stylesheet: None,
            media_probe: false,
            no_cors: false,
            redirect: Default::default(),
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
            || !self.shared.dynamic.borrow().is_empty()
            || self.runnable()
    }

    pub fn runnable(&self) -> bool {
        self.waiting.iter().any(|entry| self.ready(&entry.needs))
            || self.imports.iter().any(|entry| self.ready(&entry.needs))
    }

    pub fn ready(&self, needs: &str) -> bool {
        self.shared.sources.borrow().contains_key(needs)
            || self.shared.failed.borrow().contains(needs)
            || self.shared.declared.borrow().contains(needs)
    }
}

/// String literals that follow `from` or `import`: `import a from "./x.js"`,
/// `export * from './y.js'`, `import "./z.js"`. A call, `import("./w.js")`, names a part of an
/// application that may never be opened, and is left until it is made. Comments and strings are
/// not parsed, so this can over-report; callers treat every result as a hint only.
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
        while cursor < bytes.len() && matches!(bytes[cursor], b' ' | b'\t' | b'\n' | b'\r') {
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

    #[test]
    fn literal_scan_finds_static_specifiers_and_skips_calls_and_identifiers() {
        let found = import_literals(
            "import a from './a.js'; export * from \"../b.js\"; import './c.js'; \
             const x = import('./d.js'); const platform = 'from.js'; obj.import('./e.js'); \
             import{f}from\"./f.js\";",
        );
        assert_eq!(found, ["./a.js", "../b.js", "./c.js", "./f.js"]);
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
        assert!(graph.capped, "the page is told its modules were cut off");
    }
}
