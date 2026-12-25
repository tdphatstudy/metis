use anyhow::{bail, Context as _, Result};
use ego_tree::{NodeId, NodeRef};
use scraper::{Html, Node, Selector};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    rc::Rc,
    time::{Duration, Instant},
};

mod background;
mod bootstrap;
mod computed_style;
mod cpu_budget;
mod fragment_parser;
mod http;
mod input;
mod jobs;
mod modules;
pub(crate) use modules::is_data_address;
mod snapshot;
mod url_parser;
mod warm;
use snapshot::{from_node, DomNode};
#[cfg(test)]
use snapshot::{push_escaped, to_html};
pub use warm::discard_prepared;
pub use warm::prepare;
#[cfg(test)]
use warm::WARM_HITS;
use warm::{take_warm, Warm};

/// Scripts of a page that run. Streamed pages carry their data in hundreds of small inline ones
/// and break when the last are missing; time, memory and page size have limits of their own.
const MAX_CLASSIC_SCRIPTS: usize = 1024;
const MAX_UNAVAILABLE_SCRIPTS: usize = 100;

type BuildContext = (
    crate::Viewport,
    Option<crate::protocol::NavigationTiming>,
    Option<(String, url::Url)>,
    Rc<modules::Shared>,
    Option<Warm>,
    String,
);

/// Ticks that count as the page starting up: a framework renders its first screen in a handful of
/// large animation-frame callbacks, which the steady-state allowance would cut off.
const STARTUP_TICKS: u32 = 100;
const LARGE_SCRIPT_BYTES: usize = 256 * 1024;

/// CPU one background tick may use. Only profiles whose startup allowance is larger than the
/// normal one (the default expanded profile) get more, and only for the first `STARTUP_TICKS`.
fn tick_allowance(ticks_run: u32, startup: Duration, steady: Duration) -> Duration {
    if ticks_run < STARTUP_TICKS {
        startup.max(steady)
    } else {
        steady
    }
}

/// Resolves `import` specifiers against the importing module's address. A bare specifier is only
/// resolved through the page's import map, and fails instead of guessing when it has no entry.
struct ModuleResolver(Rc<modules::Shared>);

impl rquickjs::loader::Resolver for ModuleResolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &rquickjs::Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        // Until the page's scripts start, only the embedded parser's own modules exist and
        // they import each other by plain name, exactly as with no loader installed.
        if !self.0.armed.get() {
            if !name.starts_with('.') {
                return Ok(name.to_owned());
            }
            let mut parts: Vec<&str> = base.split('/').collect();
            parts.pop();
            for part in name.split('/') {
                match part {
                    "." => {}
                    ".." => {
                        parts.pop();
                    }
                    other => parts.push(other),
                }
            }
            return Ok(parts.join("/"));
        }
        self.0
            .resolve(base, name)
            .map(|address| self.0.name_for_import(address))
            .ok_or_else(|| rquickjs::Error::new_resolving(base, name))
    }
}

/// Serves modules from the document's prefetched scripts and from what the broker delivered.
/// An address it does not have is recorded as missing so the session can ask the broker for it;
/// the loader itself never reaches the network.
struct ModuleSet(Rc<modules::Shared>);

impl rquickjs::loader::Loader for ModuleSet {
    fn load<'js>(
        &mut self,
        ctx: &rquickjs::Ctx<'js>,
        name: &str,
        _attributes: Option<rquickjs::loader::ImportAttributes<'js>>,
    ) -> rquickjs::Result<rquickjs::Module<'js, rquickjs::module::Declared>> {
        if self.0.armed.get() {
            return self.0.load(ctx, name);
        }
        Err(rquickjs::Error::new_loading(name))
    }
}

/// Bodies admitted by the broker for one document, segregated by use.
pub struct DocumentSources<'a> {
    pub scripts: &'a BTreeMap<String, String>,
    pub styles: crate::css_import::Sources<'a>,
    pub storage: &'a crate::protocol::StoredData,
}

struct ClassicScript<'a> {
    source: Option<Cow<'a, str>>,
    slot: usize,
    index: usize,
    external: bool,
    deferred: bool,
    module: Option<String>,
}

// Resource tests use wall deadlines, and Metis admits one document VM at a
// time. Keep unrelated unit-test VMs from spending one another's CPU budget;
// production budgets and the actual stress workloads remain unchanged.
#[cfg(test)]
static VM_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[cfg(test)]
fn isolate_test_vm() -> std::sync::MutexGuard<'static, ()> {
    VM_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

#[cfg(test)]
pub fn execute(html: &[u8]) -> Result<(Vec<u8>, Vec<String>)> {
    execute_resources(html, &Default::default())
}
#[cfg(test)]
pub fn execute_resources(
    html: &[u8],
    resources: &BTreeMap<String, String>,
) -> Result<(Vec<u8>, Vec<String>)> {
    let mut session = Session::new(html, resources)?;
    session.tick(0)?;
    Ok((session.snapshot()?, session.warnings.clone()))
}

type PersistentValue = rquickjs::Persistent<rquickjs::Value<'static>>;
type PromiseRejections = RefCell<Vec<(PersistentValue, PersistentValue, bool)>>;

/// Owns the VM and bridge across events. Persistent values drop before context/runtime.
pub struct Session {
    mode: crate::limits::ResourceMode,
    bridge: rquickjs::Persistent<rquickjs::Object<'static>>,
    promise_rejections: Rc<PromiseRejections>,
    context: rquickjs::Context,
    /// Realms of blank frames, which script objects in them may outlive their elements in.
    _frames: Vec<rquickjs::Context>,
    _runtime: rquickjs::Runtime,
    deadline: Rc<Cell<Instant>>,
    pub warnings: Vec<String>,
    /// What the page wrote to its console, bounded and safe to print.
    pub console: Vec<String>,
    /// Stylesheets that arrived for links the page added, by the address as written.
    pub loaded_styles: Vec<(String, String)>,
    budget: Duration,
    /// Allowance for evaluating a large script chunk, the same as the first
    /// scripts of a document get.
    /// What one application-sized script or module may use to compile and run.
    large_script_budget: Duration,
    /// What a background tick may use while the page is still starting up.
    startup_tick_budget: Duration,
    ticks_run: u32,
    snapshot_limit: usize,
    heap_limit: usize,
    heap_failure: Cell<bool>,
    gc_threshold: Option<usize>,
    background_heap_recovered: bool,
    /// Module graph: sources, misses and the broker requests still to make.
    graph: modules::Graph,
    /// Serialized DOM and the tree/attribute/text version it was taken at, so
    /// idle background ticks do not re-serialize an unchanged document.
    snapshot_cache: RefCell<Option<(f64, Rc<Vec<u8>>)>>,
    /// Where the page was last told its elements are.
    places: Vec<u32>,
    #[cfg(test)]
    serializations: Cell<usize>,
}
impl Session {
    #[cfg(test)]
    pub fn new(html: &[u8], resources: &BTreeMap<String, String>) -> Result<Self> {
        Self::new_policy(
            html,
            resources,
            "https://metis.invalid/",
            &[],
            &Default::default(),
        )
    }
    pub fn new_policy(
        html: &[u8],
        resources: &BTreeMap<String, String>,
        base: &str,
        headers: &[String],
        limits: &crate::limits::Limits,
    ) -> Result<Self> {
        Self::new_policy_with_width(html, resources, base, headers, limits, 80)
    }
    pub fn new_policy_with_width(
        html: &[u8],
        resources: &BTreeMap<String, String>,
        base: &str,
        headers: &[String],
        limits: &crate::limits::Limits,
        columns: usize,
    ) -> Result<Self> {
        Self::new_document(html, resources, base, headers, limits, columns, None)
    }
    pub fn new_document(
        html: &[u8],
        resources: &BTreeMap<String, String>,
        base: &str,
        headers: &[String],
        limits: &crate::limits::Limits,
        columns: usize,
        timing: Option<crate::protocol::NavigationTiming>,
    ) -> Result<Self> {
        // Synthetic fixtures and diagnostic replays supply a single offline
        // corpus. Live documents always use distinct broker-admitted sources.
        Self::new_document_with_sources(
            html,
            DocumentSources {
                scripts: resources,
                styles: crate::css_import::Sources {
                    raw: resources,
                    expanded: &BTreeMap::new(),
                },
                storage: &Default::default(),
            },
            base,
            headers,
            limits,
            columns,
            timing,
        )
    }
    pub fn new_document_with_sources(
        html: &[u8],
        sources: DocumentSources<'_>,
        base: &str,
        headers: &[String],
        limits: &crate::limits::Limits,
        viewport: impl Into<crate::Viewport>,
        timing: Option<crate::protocol::NavigationTiming>,
    ) -> Result<Self> {
        let resources = sources.scripts;
        let expanded = sources.styles.expanded;
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        if html.len() > limits.page_bytes.min(limits.mode.page_bytes_ceiling()) {
            bail!("HTML exceeds input limit");
        }
        let document = Html::parse_document(&String::from_utf8_lossy(html));
        let values = crate::csp::combined(&document, headers)?;
        let policy = crate::csp::Policy::new(base, &values);
        let document_url = url::Url::parse(base)?;
        let admitted_base = crate::html_tree::base_href(&document).and_then(|href| {
            let target = document_url.join(href).ok()?;
            policy.base(&target).then(|| (href.to_owned(), target))
        });
        let resource_base = admitted_base
            .as_ref()
            .map_or(&document_url, |(_, base)| base);
        let mut scripts = Vec::new();
        let mut script_indices = HashMap::new();
        let mut warnings = Vec::new();
        let (mut executable, mut unavailable) = (0, 0);
        let mut inline_modules = 0usize;
        let warm = take_warm(limits);
        let modules = warm.as_ref().map_or_else(
            || Rc::new(modules::Shared::default()),
            |warm| warm.modules.clone(),
        );
        *modules.policy.borrow_mut() = Some(policy.clone());
        // The first inline import map, under the same CSP rule as any other inline script.
        if let Some(node) = document
            .select(&Selector::parse("script[type=importmap]").expect("static selector"))
            .find(|node| crate::html_tree::active(*node) && node.value().attr("src").is_none())
        {
            let source = node.text().collect::<String>();
            if !policy.inline(&source, true, false, node.value().attr("nonce")) {
                warnings.push("Import map blocked by CSP".into());
            } else {
                match modules::ImportMap::parse(&source, resource_base) {
                    Ok(map) => *modules.map.borrow_mut() = map,
                    Err(message) => warnings.push(message),
                }
            }
        }
        for script in document
            .select(&Selector::parse("script").expect("static selector"))
            .filter(|node| crate::html_tree::active(*node))
        {
            let Some(kind) = crate::html_tree::script_kind(script.value()) else {
                continue;
            };
            let module = kind == crate::html_tree::ScriptKind::Module;
            if module {
                inline_modules += 1;
            }
            let attrs = script.value();
            let src = attrs.attr("src");
            let source = if let Some(src) = src {
                let own = modules::is_data_address(src);
                let allowed = resource_base.join(src).is_ok_and(|u| {
                    if attrs
                        .attr("crossorigin")
                        .is_some_and(|v| v.eq_ignore_ascii_case("use-credentials"))
                        && u.origin() != document_url.origin()
                    {
                        return false;
                    }
                    policy.resource_integrity(
                        &u,
                        true,
                        attrs.attr("nonce"),
                        attrs.attr("integrity"),
                    )
                });
                // A script written into its own address is here already.
                let body = match own {
                    true if allowed => modules::data_script(src).map(Cow::Owned),
                    true => None,
                    false => resources.get(src).map(|body| Cow::Borrowed(body.as_str())),
                };
                body.filter(|body| {
                    allowed
                        && attrs
                            .attr("integrity")
                            .is_none_or(|s| crate::csp::integrity_matches(s, body))
                })
            } else {
                let source = script.text().collect::<String>();
                if !policy.inline(&source, true, false, attrs.attr("nonce")) {
                    warnings.push("Inline script blocked by CSP".into());
                    continue;
                }
                Some(Cow::Owned(source))
            };
            if source.is_some() {
                if executable == MAX_CLASSIC_SCRIPTS {
                    let left_out = "Script limit: some scripts of this page did not run";
                    if warnings.last().is_none_or(|last| last != left_out) {
                        warnings.push(left_out.into());
                    }
                    continue;
                }
                executable += 1;
            } else {
                warnings.push("External script unavailable or blocked".into());
                if unavailable == MAX_UNAVAILABLE_SCRIPTS {
                    continue;
                }
                unavailable += 1;
            }
            if !module && source.is_some() {
                let address = src
                    .and_then(|src| resource_base.join(src).ok())
                    .unwrap_or_else(|| resource_base.clone());
                modules
                    .script_bases
                    .borrow_mut()
                    .insert(format!("metis-script-{executable}"), address.into());
            }
            let slot = scripts.len() + 1;
            script_indices.insert(script.id(), slot);
            // Entry modules are named by their absolute address, so an `import` of the same
            // address finds the declared module instead of declaring it twice.
            let entry = module.then(|| {
                src.and_then(|src| resource_base.join(src).ok())
                    .map_or_else(
                        || format!("{}#metis-inline-module-{inline_modules}", resource_base),
                        |url| url.to_string(),
                    )
            });
            modules.grants.borrow_mut().insert(
                entry
                    .clone()
                    .unwrap_or_else(|| format!("metis-script-{executable}")),
                modules::Grant {
                    nonce: attrs.attr("nonce").map(str::to_owned),
                    parser_inserted: true,
                },
            );
            scripts.push(ClassicScript {
                source,
                slot,
                index: executable,
                external: src.is_some(),
                // Module scripts are deferred by default, whatever their attributes.
                deferred: module
                    || (src.is_some()
                        && attrs.attr("defer").is_some()
                        && attrs.attr("async").is_none()),
                module: entry,
            });
        }
        scripts.sort_by_key(|script| script.deferred);
        // Seed the module graph before requesting missing imports from the broker.
        let module_sources =
            Selector::parse("script[src], link[rel~=modulepreload]").expect("static selector");
        for node in document
            .select(&module_sources)
            .filter(|n| crate::html_tree::active(*n))
        {
            let attrs = node.value();
            let Some(target) = attrs.attr("src").or_else(|| attrs.attr("href")) else {
                continue;
            };
            let Ok(url) = resource_base.join(target) else {
                continue;
            };
            if !policy.resource_integrity(&url, true, attrs.attr("nonce"), attrs.attr("integrity"))
            {
                continue;
            }
            if let Some(body) = resources.get(target).filter(|body| {
                attrs
                    .attr("integrity")
                    .is_none_or(|s| crate::csp::integrity_matches(s, body))
            }) {
                modules
                    .sources
                    .borrow_mut()
                    .entry(url.to_string())
                    .or_insert_with(|| body.clone());
            }
        }
        let dom = from_node(
            document.tree.root(),
            0,
            &mut 0,
            &mut computed_style::Styles {
                policy: &policy,
                base: resource_base,
                resources: sources.styles.raw,
                expanded,
                unrestricted_inline: policy.unrestricted_style_attributes(),
                remaining_rules: computed_style::RULES,
                remaining_bytes: computed_style::BYTES,
            },
            &script_indices,
        )
        .context("DOM input construction failed")?;
        // The browser arena and VM input do not need to coexist during evaluation.
        drop(document);
        Self::build(
            dom,
            scripts,
            warnings,
            policy,
            limits,
            base,
            (
                viewport.into(),
                timing,
                admitted_base,
                modules,
                warm,
                serde_json::to_string(sources.storage)?,
            ),
        )
    }

    fn build(
        mut dom: DomNode,
        scripts: Vec<ClassicScript<'_>>,
        mut warnings: Vec<String>,
        policy: crate::csp::Policy,
        limits: &crate::limits::Limits,
        document_url: &str,
        (viewport, timing, admitted_base, modules, warm, storage): BuildContext,
    ) -> Result<Self> {
        fn strip_handlers(node: &mut DomNode, policy: &crate::csp::Policy) {
            node.attrs.retain(|key, value| {
                !key.starts_with("on") || policy.inline(value, true, true, None)
            });
            for child in &mut node.children {
                strip_handlers(child, policy);
            }
            if let Some(content) = &mut node.template_content {
                strip_handlers(content, policy);
            }
        }
        strip_handlers(&mut dom, &policy);
        let mut console = Vec::new();
        let heap_limit = limits.javascript_memory_mb * 1024 * 1024;
        // QuickJS can grow its automatic GC threshold above the heap cap.
        // Re-arm collection at task boundaries for large-document profiles.
        let gc_threshold =
            (limits.mode == crate::limits::ResourceMode::Expanded).then_some(heap_limit * 2 / 3);
        let mut graph = modules::Graph::new(modules.clone());
        let large_script_budget =
            Duration::from_millis(limits.javascript_large_script_timeout_ms());
        // Small pages must still fall back to their original HTML before the
        // broker's first deadline. Only count code admitted for execution.
        let script_bytes: usize = scripts
            .iter()
            .filter_map(|s| s.source.as_ref())
            .map(|s| s.len())
            .sum();
        let startup_tick_budget = if script_bytes > LARGE_SCRIPT_BYTES {
            large_script_budget
        } else {
            Duration::from_millis(limits.javascript_startup_timeout_ms())
        };
        let budget = Duration::from_millis(limits.javascript_timeout_ms);
        let Warm {
            build_dom,
            frame_globals,
            frames,
            context,
            runtime,
            deadline,
            promise_rejections,
            ..
        } = warm.map_or_else(|| Warm::new(limits, modules.clone()), Ok)?;
        // A frame inherits its parent's policy: its realm must not be a way to compile strings.
        if !policy.eval() {
            for frame in &frames {
                frame.with(|ctx| {
                    ctx.eval::<(), _>(include_str!("lockdown.js"))
                        .context("CSP lockdown failed")
                })?;
            }
        }
        let bridge = context.with(|ctx| -> Result<_> {
            let build_dom = build_dom
                .restore(&ctx)
                .context("Prepared DOM bridge unavailable")?;
            // One uninterrupted budget covers all document input, DOM construction,
            // admitted scripts, microtasks and initial events. No per-script reset.
            cpu_budget::arm(&deadline, startup_tick_budget);
            let timer_limit = match limits.mode {
                crate::limits::ResourceMode::Standard => 100,
                crate::limits::ResourceMode::Expanded => 256,
            };
            ctx.globals().set("__metisTimerLimit", timer_limit)?;
            ctx.globals()
                .set("__metisViewportColumns", viewport.columns)?;
            ctx.globals().set("__metisViewportRows", viewport.rows)?;
            ctx.globals()
                .set("__metisNavigationTiming", serde_json::to_string(&timing)?)?;
            ctx.globals().set(
                "__metisLocationParts",
                serde_json::to_string(&crate::protocol::LocationParts::new(document_url)?)?,
            )?;
            ctx.globals().set(
                "__metisAdmittedBase",
                serde_json::to_string(
                    &admitted_base.as_ref().map(|(raw, url)| (raw, url.as_str())),
                )?,
            )?;
            ctx.globals().set("__metisStoredData", storage)?;
            let observer_multiplier = match (limits.mode, limits.javascript_memory_mb) {
                (crate::limits::ResourceMode::Expanded, 128..) => 8,
                (crate::limits::ResourceMode::Expanded, 64..) => 4,
                _ => 1,
            };
            ctx.globals()
                .set("__metisObserverMultiplier", observer_multiplier)?;
            ctx.globals().set(
                "__metisStyleAttributesAllowed",
                policy.unrestricted_style_attributes(),
            )?;
            ctx.globals().set(
                "__metisInlineScripts",
                serde_json::to_string(&policy.inline_scripts())?,
            )?;
            let initial_tree = serde_json::to_string(&dom)?;
            drop(dom);
            ctx.globals().set("__metisInput", initial_tree)?;
            ctx.globals().set(
                "__metisEnvironment",
                serde_json::to_string(&crate::environment::navigator())?,
            )?;
            let bridge = build_dom.call::<_, rquickjs::Object>(());
            if bridge.is_err() {
                let error = ctx.catch();
                Self::ensure_budget(&deadline).context("DOM bootstrap failed")?;
                let detail = error.as_exception().and_then(|e| e.message());
                let detail = crate::engine::safe_text(&detail.unwrap_or_default());
                bail!(
                    "DOM bootstrap failed: {}{}",
                    detail.chars().take(180).collect::<String>(),
                    Self::failure_place(&error)
                );
            }
            let bridge = bridge.context("DOM bootstrap failed")?;
            if !policy.eval() {
                ctx.eval::<(), _>(include_str!("lockdown.js"))
                    .context("CSP lockdown failed")?;
            }
            let add_frame: rquickjs::Function = bridge.get("addFrameRealm")?;
            for global in frame_globals {
                add_frame.call::<_, ()>((global.restore(&ctx)?,))?;
            }
            let emit_script_error: rquickjs::Function = bridge.get("emitScriptError")?;
            let script_state: rquickjs::Object = bridge.get("scriptState")?;
            let script_event: rquickjs::Function = bridge.get("scriptEvent")?;
            let notify_script = |slot, event: &str| -> Result<()> {
                script_event.call::<_, ()>((slot, event))?;
                jobs::checkpoint(&ctx, &deadline)
            };
            ctx.store_userdata(modules::ImportBridge(bridge.get("importStub")?))
                .map_err(|_| anyhow::anyhow!("Module bridge unavailable"))?;
            // The embedded parser modules above were declared before the page's graph was reachable.
            modules.armed.set(true);
            let interactive: rquickjs::Function = bridge.get("interactive")?;
            let mut is_interactive = false;
            for script in scripts {
                if script.deferred && !is_interactive {
                    interactive.call::<_, ()>(())?;
                    is_interactive = true;
                    jobs::checkpoint(&ctx, &deadline)?;
                }
                let Some(source) = script.source else {
                    notify_script(script.slot, "error")?;
                    continue;
                };
                let index = script.index;
                // QuickJS's Rust wrapper defaults to strict mode. HTML classic
                // scripts instead opt in through their own "use strict" directive.
                let mut options = rquickjs::context::EvalOptions::default();
                options.strict = false;
                options.filename = Some(format!("metis-script-{index}"));
                script_state.set("index", script.slot)?;
                let evaluation = if let Some(name) = script.module.as_deref() {
                    // The loader serves prefetched scripts and what the broker delivers; a
                    // missing import defers this module until the broker answers for it.
                    let source = source.into_owned();
                    modules.missing.borrow_mut().clear();
                    let outcome = modules
                        .declare(&ctx, name, &source)
                        .and_then(|module| module.eval())
                        .map(|_| ());
                    let miss = modules.missing.borrow_mut().pop();
                    match (outcome, miss) {
                        (Err(_), Some(needs)) => {
                            ctx.catch();
                            graph.hint(name, &source);
                            graph.want(needs.clone());
                            graph.waiting.push(modules::Waiting {
                                name: name.to_owned(),
                                source,
                                label: index,
                                needs,
                            });
                            Ok(())
                        }
                        (outcome, _) => outcome,
                    }
                } else {
                    ctx.eval_with_options::<(), _>(source.into_owned().into_bytes(), options)
                };
                if let Err(failure) = evaluation {
                    if !cpu_budget::overdue(&deadline) {
                        let (error, detail) = if matches!(failure, rquickjs::Error::Exception) {
                            let error = ctx.catch();
                            let detail = error
                                .as_exception()
                                .and_then(|e| e.message())
                                .or_else(|| {
                                    error.as_string().and_then(|value| value.to_string().ok())
                                })
                                .unwrap_or_else(|| {
                                    if error.is_null() {
                                        "threw null".into()
                                    } else if error.is_undefined() {
                                        "threw undefined".into()
                                    } else {
                                        "threw a value without an error message".into()
                                    }
                                });
                            (Some(error), detail)
                        } else {
                            (None, failure.to_string())
                        };
                        let detail: String = crate::engine::safe_text(&detail)
                            .replace(['\n', '\t'], " ")
                            .chars()
                            .take(180)
                            .collect();
                        let place = error.as_ref().map(Self::failure_place).unwrap_or_default();
                        let canceled = if let Some(error) = error {
                            match emit_script_error.call::<_, bool>((error, detail.as_str())) {
                                Ok(canceled) => canceled,
                                Err(_) => {
                                    ctx.catch();
                                    false
                                }
                            }
                        } else {
                            false
                        };
                        if !canceled {
                            warnings.push(format!("Script {index}: {detail}{place}"));
                        }
                    } else if matches!(failure, rquickjs::Error::Exception) {
                        ctx.catch();
                    }
                }
                if cpu_budget::overdue(&deadline) {
                    bail!("JavaScript execution deadline exceeded (script {index} evaluation)");
                }
                // A completed classic script is a microtask checkpoint. Drain
                // bounded native promise/observer jobs before the next script
                // or DOMContentLoaded, within the same document CPU budget.
                let result = jobs::checkpoint(&ctx, &deadline);
                script_state.set("index", 0)?;
                result.map_err(|error| anyhow::anyhow!("{error} (script {index} microtasks)"))?;
                if script.external {
                    notify_script(script.slot, "load")?;
                }
            }
            for (method, phase) in [
                ("interactive", "interactive readystatechange"),
                ("contentLoaded", "DOMContentLoaded"),
                ("complete", "document load"),
            ] {
                let task: rquickjs::Function = bridge.get(method)?;
                if task.call::<_, ()>(()).is_err() {
                    ctx.catch();
                    warnings.push(format!("Page initialization event failed ({phase})"));
                }
                Self::ensure_budget(&deadline)
                    .with_context(|| format!("{phase} event deadline"))?;
                jobs::checkpoint(&ctx, &deadline)
                    .with_context(|| format!("{phase} microtask deadline"))?;
            }
            let tick: rquickjs::Function = bridge.get("tick")?;
            if tick.call::<_, usize>((0u32, false)).is_err() {
                ctx.catch();
                warnings.push("Timer callback failed".into());
            }
            Self::ensure_budget(&deadline).context("Initial timer deadline")?;
            // Initial zero-delay timers may queue promise/observer jobs, but
            // port messages are separate tasks driven by subsequent ticks.
            jobs::checkpoint(&ctx, &deadline).context("Initial timer microtask deadline")?;
            Self::drain_errors(&bridge, &mut warnings, &mut console)
                .context("Initial event diagnostic drain failed")?;
            warnings.truncate(100);
            Ok(rquickjs::Persistent::save(&ctx, bridge))
        })?;
        Ok(Self {
            bridge,
            promise_rejections,
            context,
            _frames: frames,
            _runtime: runtime,
            deadline,
            warnings,
            console,
            loaded_styles: Vec::new(),
            budget,
            large_script_budget,
            startup_tick_budget,
            ticks_run: 0,
            snapshot_limit: limits.mode.page_bytes_ceiling(),
            heap_limit,
            heap_failure: Cell::new(false),
            mode: limits.mode,
            gc_threshold,
            background_heap_recovered: false,
            snapshot_cache: RefCell::new(None),
            places: Vec::new(),
            graph,
            #[cfg(test)]
            serializations: Cell::new(0),
        })
    }
    fn drain_errors(
        bridge: &rquickjs::Object<'_>,
        warnings: &mut Vec<String>,
        console: &mut Vec<String>,
    ) -> Result<()> {
        let take: rquickjs::Function = bridge.get("takeConsole")?;
        let printed: String = take.call(())?;
        for line in printed.split_terminator('\0') {
            if console.len() == crate::engine::CONSOLE_LINES {
                break;
            }
            console.push(
                crate::engine::safe_text(line)
                    .replace(['\n', '\r', '\t'], " ")
                    .chars()
                    .take(crate::engine::CONSOLE_WIDTH)
                    .collect(),
            );
        }
        let take: rquickjs::Function = bridge.get("takeErrors")?;
        let reported: String = take.call(())?;
        for detail in reported.split_terminator('\0').map(str::to_owned) {
            if !warnings.contains(&detail) && warnings.len() < 100 {
                warnings.push(detail);
            }
        }
        Ok(())
    }
    fn ensure_budget(deadline: &Cell<Instant>) -> Result<()> {
        if cpu_budget::overdue(deadline) {
            bail!("JavaScript execution deadline exceeded");
        }
        Ok(())
    }
    fn reset_deadline(&self) {
        cpu_budget::arm(&self.deadline, self.budget);
    }
    fn rearm_collection(&self) {
        if let Some(threshold) = self.gc_threshold {
            self._runtime.set_gc_threshold(threshold);
        }
    }
    /// Error values belong to the page. Only report heap exhaustion after an
    /// allocation failure with a nearly full heap even after collection.
    /// Avoid a full heap walk in the normal tick and snapshot paths.
    pub fn take_heap_exhaustion(&self) -> bool {
        if !self.heap_failure.replace(false) {
            return false;
        }
        self._runtime.memory_usage().malloc_size >= (self.heap_limit * 95 / 100) as i64
    }
}

#[cfg(test)]
mod character_data_tests;
#[cfg(test)]
mod console_tests;
#[cfg(test)]
mod custom_element_tests;
#[cfg(test)]
mod document_tests;
#[cfg(test)]
mod event_tests;
#[cfg(test)]
mod frame_tests;
#[cfg(test)]
mod html_element_tests;
#[cfg(test)]
mod html_fragment_tests;
#[cfg(test)]
mod idle_tests;
#[cfg(test)]
mod indexeddb_tests;
#[cfg(test)]
mod location_tests;
#[cfg(test)]
mod media_tests;
#[cfg(test)]
mod messaging_tests;
#[cfg(test)]
mod mutation_tests;
#[cfg(test)]
mod namespace_tests;
#[cfg(test)]
mod platform_tests;
#[cfg(test)]
mod scheduling_tests;
#[cfg(test)]
mod selector_tests;
#[cfg(test)]
mod style_tests;
#[cfg(test)]
mod template_tests;
#[cfg(test)]
mod traversal_tests;
#[cfg(test)]
mod warm_tests;
#[cfg(test)]
mod web_api_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classic_scripts_opt_into_strict_mode_instead_of_forcing_it_on_pages() {
        let (html, warnings) = execute(br#"<p id='result'>before</p><script>
            metisSloppyGlobal=7;
            if(window.metisSloppyGlobal!==7 || (function(){return this;})()!==window)throw new Error('sloppy classic script');
            navigator.userAgent='ignored';
            </script><script>'use strict';
            let rejected=0;
            try{metisStrictGlobal=9;}catch(error){if(error instanceof ReferenceError)rejected++;}
            try{navigator.userAgent='forbidden';}catch(error){if(error instanceof TypeError)rejected++;}
            if(rejected!==2 || (function(){return this;})()!==undefined || typeof metisStrictGlobal!=='undefined' || !navigator.userAgent.startsWith('Metis/'))throw new Error('strict directive');
            document.getElementById('result').textContent='Classic strictness verified';
            </script>"#).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(crate::engine::render(&html, 80)
            .unwrap()
            .text()
            .contains("Classic strictness verified"));
    }
    #[test]
    fn navigator_exposes_real_bounded_identity_without_native_capabilities() {
        let (html, warnings) = execute(br#"<p id='result'>before</p><script>
            const check=(value,message)=>{if(!value)throw new Error(message);};
            check(window.navigator===navigator && clientInformation===navigator && navigator instanceof Navigator,'navigator identity');
            check(navigator.userAgent.startsWith('Metis/') && navigator.platform.startsWith('Linux '),'Metis identity');
            check(navigator.appVersion==='' && navigator.appName==='Netscape' && navigator.product==='Gecko','legacy metadata');
            check(navigator.language==='en-US' && navigator.languages[0]===navigator.language && navigator.languages===navigator.languages,'stable preferences');
            check(Object.isFrozen(navigator.languages) && Object.prototype.toString.call(navigator)==='[object Navigator]','navigator shape');
            let rejected=0;try{new Navigator();}catch(e){if(e instanceof TypeError)rejected++;}
            try{Object.getOwnPropertyDescriptor(Navigator.prototype,'userAgent').get.call({});}catch(e){if(e instanceof TypeError)rejected++;}
            try{navigator.languages.push('unexpected');}catch(e){if(e instanceof TypeError)rejected++;}
            check(rejected===3,'construct/brand/frozen guards');
            navigator.userAgent='pretend browser';check(navigator.userAgent.startsWith('Metis/'),'read-only identity');
            check(typeof __metisEnvironment==='undefined' && typeof navigator.serviceWorker==='undefined' && typeof Worker==='undefined' && typeof WebAssembly==='undefined','no leaked state or fake capabilities');
            check(navigator.sendBeacon('https://different.invalid/beacon','text')===false,'cross-origin beacon denied');
            for(const action of [()=>navigator.sendBeacon(),()=>navigator.sendBeacon('file:///tmp'),()=>Navigator.prototype.sendBeacon.call({},'/beacon')]){
                try{action();throw new Error('invalid beacon accepted');}catch(e){if(!(e instanceof TypeError))throw e;}
            }
            document.getElementById('result').textContent='Navigator metadata verified '+navigator.userAgent;
            </script>"#).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let text = crate::engine::render(&html, 80).unwrap().text();
        assert!(text.contains(&format!(
            "Navigator metadata verified {}",
            crate::environment::USER_AGENT
        )));
    }
    #[test]
    fn fragments_transfer_real_nodes_and_keep_tree_relationships() {
        let (html, warnings) = execute(
            r#"<!doctype html><!--initial comment--><p id='result'>before</p><div id='host'><b id='tail'>tail</b></div><script>
            const check=(value,message)=>{if(!value)throw new Error(message);};
            const host=document.getElementById('host'),tail=document.getElementById('tail');
            const fragment=document.createDocumentFragment();
            check(fragment instanceof DocumentFragment && fragment.nodeType===11,'fragment type');
            check(fragment instanceof Node && !(fragment instanceof Element) && !(document instanceof Element),'node inheritance');
            check(Node.DOCUMENT_FRAGMENT_NODE===fragment.DOCUMENT_FRAGMENT_NODE && fragment.nodeType===Node.DOCUMENT_FRAGMENT_NODE,'node constants');
            check(fragment.nodeName==='#document-fragment' && fragment.ownerDocument===document,'fragment identity');
            check(fragment.getRootNode()===fragment && !fragment.isConnected,'detached root');
            check(document.ownerDocument===null && document.textContent===null,'document data');
            check(document.firstChild.nodeType===10 && document.firstChild.nodeName==='html','doctype');
            check(document.firstChild.nextSibling.nodeType===8,'comment node');
            const span=document.createElement('span');span.id='moved';span.textContent='Tiếng Việt 日本語';
            check(span instanceof Element && span instanceof HTMLElement && host instanceof Element,'element inheritance');
            const comment=document.createComment('hidden comment');
            fragment.append('prefix ',span,comment);
            check(fragment.textContent==='prefix Tiếng Việt 日本語','comments excluded from text');
            check(fragment.getElementById('moved')===span && document.getElementById('moved')===null,'fragment lookup');
            check(host.insertBefore(fragment,tail)===fragment,'insertion result');
            check(!fragment.hasChildNodes() && fragment.childElementCount===0,'fragment emptied');
            check(host.firstChild.nodeType===3 && host.firstElementChild===span && host.lastElementChild===tail,'child traversal');
            check(span.previousSibling===host.firstChild && span.nextSibling===comment && span.nextElementSibling===tail,'siblings');
            check(tail.previousElementSibling===span && tail.nextSibling===null,'element siblings');
            check(span.parentElement===host && span.ownerDocument===document && span.isConnected,'connection');
            check(host.contains(span) && span.contains(span) && !span.contains(host) && !host.contains(null),'contains');
            check(span.getRootNode()===document && document.getElementById('moved')===span,'document lookup');
            let clicks=0;span.addEventListener('click',()=>clicks++);
            fragment.appendChild(span);check(!span.isConnected && span.getRootNode()===fragment,'detach');
            check(document.getElementById('moved')===null,'removed ID');
            host.prepend(fragment);span.dispatchEvent(new Event('click'));
            check(clicks===1 && host.firstChild===span && fragment.firstChild===null,'move retains listeners');
            document.getElementById('result').textContent='Fragment tree verified';
            </script>"#.as_bytes(),
        ).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let text = crate::engine::render(&html, 80).unwrap().text();
        assert!(text.contains("Fragment tree verified"));
        assert!(text.contains("Tiếng Việt 日本語"));
        assert!(!text.contains("hidden comment"));
    }
    #[test]
    fn replacement_and_variadic_operations_preserve_order_and_references() {
        let (html, warnings) = execute(br#"<div id='host'><i id='a'>a</i><i id='b'>b</i><i id='c'>c</i></div><p id='result'>before</p><script>
            const check=(value,message)=>{if(!value)throw new Error(message);};
            const host=document.getElementById('host'),a=document.getElementById('a'),b=document.getElementById('b'),c=document.getElementById('c');
            const replacement=document.createDocumentFragment();replacement.append('x','y');
            check(host.replaceChild(replacement,b)===b && b.parentNode===null,'replace result');
            check(host.textContent==='axyc' && !replacement.hasChildNodes(),'fragment replacement order');
            check(host.replaceChild(c,a)===a && host.textContent==='cxy','existing sibling replacement');
            const text=host.lastChild;check(host.replaceChild(text,text)===text && host.textContent==='cxy','self replacement');
            host.replaceChildren(c,' ',c,7,null);
            check(host.textContent===' c7null' && c===host.children[0],'variadic conversion and repeated node');
            const old=host.firstChild;host.textContent='';
            check(!host.hasChildNodes() && old.parentNode===null && c.parentNode===null,'empty text clears');
            host.append('a',undefined);host.prepend('p',false);
            check(host.textContent==='pfalseaundefined','DOMString conversion');
            host.replaceChildren();check(host.firstChild===null,'empty replacement');
            document.getElementById('result').textContent='Replacement order verified';
            </script>"#).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(crate::engine::render(&html, 80)
            .unwrap()
            .text()
            .contains("Replacement order verified"));
    }
    #[test]
    fn invalid_tree_operations_throw_without_destroying_single_node_inputs() {
        let (html, warnings) = execute(br#"<!doctype html><div id='host'><b id='child'>retained child</b></div><p id='result'>before</p><script>
            const host=document.getElementById('host'),child=document.getElementById('child');
            const syntax=new DOMException('bad selector','SyntaxError');
            if(!(syntax instanceof Error) || syntax.code!==DOMException.SYNTAX_ERR || syntax.name!=='SyntaxError' || syntax.message!=='bad selector' || new DOMException('','constructor').code!==0 || Object.prototype.toString.call(syntax)!=='[object DOMException]')throw new Error('DOMException metadata');
            const reject=(action,name)=>{try{action();}catch(e){if(e.name===name && (name==='TypeError' || e instanceof DOMException))return;throw e;}throw new Error('missing '+name);};
            reject(()=>child.appendChild(host),'HierarchyRequestError');
            reject(()=>host.replaceChildren(host),'HierarchyRequestError');
            reject(()=>host.insertBefore(document.createElement('i'),document.createElement('u')),'NotFoundError');
            reject(()=>host.replaceChild(document.createElement('i'),document.createElement('u')),'NotFoundError');
            reject(()=>child.firstChild.appendChild(document.createElement('i')),'HierarchyRequestError');
            reject(()=>host.appendChild(document),'HierarchyRequestError');
            reject(()=>host.appendChild(document.firstChild),'HierarchyRequestError');
            reject(()=>document.appendChild(document.createTextNode('forbidden')),'HierarchyRequestError');
            reject(()=>document.appendChild(document.createElement('extra')),'HierarchyRequestError');
            reject(()=>host.removeChild({}),'TypeError');
            reject(()=>host.contains({}),'TypeError');
            reject(()=>host.append(Symbol('unsupported text')),'TypeError');
            reject(()=>host.insertBefore(child),'TypeError');
            reject(()=>host.replaceChild(child,null),'TypeError');
            const fragment=new DocumentFragment();fragment.append(document.createElement('a'),document.createElement('b'));
            reject(()=>document.replaceChildren(fragment),'HierarchyRequestError');
            if(fragment.childElementCount!==2 || host.firstChild!==child || !child.isConnected || document.firstChild.nodeType!==10)throw new Error('failed insertion mutated input');
            document.getElementById('result').textContent='Invalid tree operations rejected';
            </script>"#).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(crate::engine::render(&html, 80)
            .unwrap()
            .text()
            .contains("Invalid tree operations rejected"));
    }
    #[test]
    fn fragment_batches_keep_collection_identity_and_comments_cannot_inject_markup() {
        let (html, warnings) = execute(br#"<div id='host'><b id='tail'>tail</b></div><p id='result'>Readable result</p><script>
            const host=document.getElementById('host'),tail=document.getElementById('tail');
            const fragment=new DocumentFragment(),children=fragment.childNodes,hostChildren=host.childNodes;
            for(let i=0;i<2000;i++){const node=document.createElement('span');node.textContent='x';fragment.appendChild(node);}
            host.insertBefore(fragment,tail);
            if(children!==fragment.childNodes || children.length!==0 || host.childNodes!==hostChildren || host.childElementCount!==2001 || host.lastChild!==tail)throw new Error('batch identity/order');
            host.replaceChildren(tail);
            if(host.childNodes!==hostChildren || host.firstChild!==tail || host.childElementCount!==1)throw new Error('replacement collection');
            host.appendChild(document.createComment('--><meta http-equiv="Content-Security-Policy" content="script-src none"><style>p{display:none}</style><!--'));
            document.getElementById('result').textContent='Batch and comment boundary verified';
            </script>"#).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let page = crate::engine::render(&html, 80).unwrap();
        assert!(page.text().contains("Batch and comment boundary verified"));
        assert!(page.policies.is_empty());
    }
    #[test]
    fn literal_ids_follow_current_tree_order_after_mutations() {
        let (html, warnings) = execute(
            br#"<p id='a:b'>first</p><p id='a:b'>second</p><script>
            const first=document.getElementById('a:b');
            if(first.textContent!=='first')throw new Error('first tree match');
            document.body.appendChild(first);
            const second=document.getElementById('a:b');
            if(second.textContent!=='second')throw new Error('reordered match');
            second.remove();first.id='renamed';
            if(document.getElementById('a:b')!==null)throw new Error('stale id');
            const detached=document.createElement('b');detached.id='detached';
            if(document.getElementById('detached')!==null)throw new Error('detached match');
            document.getElementById('renamed').textContent='literal ID lookup verified';
        </script>"#,
        )
        .unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(crate::engine::render(&html, 80)
            .unwrap()
            .text()
            .contains("literal ID lookup verified"));
    }
    #[test]
    fn mutation_events_promises_and_timers() {
        let (html,warnings)=execute(br#"<p id="out">old</p><script>const out=document.getElementById('out');out.textContent='new';document.addEventListener('DOMContentLoaded',()=>{const e=document.createElement('b');e.textContent='event';document.body.appendChild(e);});Promise.resolve().then(()=>out.setAttribute('class','done'));setTimeout(()=>document.title='Timer title',0);</script>"#).unwrap();
        let rendered = crate::engine::render(&html, 80).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(rendered.text().contains("new"));
        assert!(rendered.text().contains("event"));
        assert_eq!(rendered.title, "Timer title");
        assert!(String::from_utf8(html).unwrap().contains("class=\"done\""));
    }
    #[test]
    fn classic_script_diagnostics_distinguish_thrown_values_from_missing_messages() {
        let (_, warnings) = execute(
            br#"<script>throw 'text failure';</script><script>throw null;</script><script>throw undefined;</script>"#,
        )
        .unwrap();
        assert_eq!(
            warnings,
            [
                "Script 1: text failure",
                "Script 2: threw null",
                "Script 3: threw undefined"
            ]
        );
    }

    #[test]
    fn unsupported_api_preserves_initial_page() {
        let (html, warnings) =
            execute(b"<p>readable</p><script>new RTCPeerConnection()</script>").unwrap();
        assert!(!warnings.is_empty());
        assert!(crate::engine::render(&html, 80)
            .unwrap()
            .text()
            .contains("readable"));
    }
    #[test]
    fn vm_preserves_state_between_events_and_ticks() {
        let mut session=Session::new(b"<a id='counter' href='/next'>zero</a><script>let count=0;document.getElementById('counter').addEventListener('click',e=>{e.preventDefault();document.getElementById('counter').textContent=String(++count);});setTimeout(()=>document.title='delayed',100);</script>",&Default::default()).unwrap();
        let snapshot = session.snapshot().unwrap();
        let html = Html::parse_document(std::str::from_utf8(&snapshot).unwrap());
        let id: usize = html
            .select(&Selector::parse("#counter").unwrap())
            .next()
            .unwrap()
            .value()
            .attr("data-metis-node-id")
            .unwrap()
            .parse()
            .unwrap();
        assert!(session.event(id, "click", None).unwrap());
        assert!(session.event(id, "click", None).unwrap());
        assert!(crate::engine::render(&session.snapshot().unwrap(), 80)
            .unwrap()
            .text()
            .contains("2"));
        session.tick(50).unwrap();
        assert!(crate::engine::render(&session.snapshot().unwrap(), 80)
            .unwrap()
            .title
            .is_empty());
        session.tick(100).unwrap();
        assert_eq!(
            crate::engine::render(&session.snapshot().unwrap(), 80)
                .unwrap()
                .title,
            "delayed"
        );
    }
    /// Runs a page the way the worker does, answering module requests from `lazy` and refusing
    /// everything else with a 404. Returns the final HTML, the warnings and every request seen.
    pub(super) fn execute_with_broker(
        html: &[u8],
        resources: &BTreeMap<String, String>,
        lazy: &BTreeMap<String, String>,
    ) -> (String, Vec<String>, Vec<crate::protocol::ScriptHttpRequest>) {
        let mut session = Session::new(html, resources).unwrap();
        let mut seen = Vec::new();
        for step in 0..60u32 {
            session.tick(step * 100).unwrap();
            while let Some(request) = session.take_script_http().unwrap() {
                request.validate().unwrap();
                let mut result = crate::protocol::ScriptHttpResult {
                    id: request.id,
                    url: request.target.clone(),
                    ..Default::default()
                };
                match lazy.get(&request.target) {
                    Some(text) => {
                        result.status = 200;
                        result.status_text = "OK".into();
                        result.text = text.clone();
                    }
                    None => {
                        result.status = 404;
                        result.status_text = "Not Found".into();
                    }
                }
                seen.push(request);
                session.complete_script_http(&result).unwrap();
            }
        }
        let html = String::from_utf8(session.snapshot().unwrap()).unwrap();
        (html, session.warnings.clone(), seen)
    }

    #[test]
    fn import_free_module_scripts_run_deferred_in_strict_mode_and_importing_ones_fail_closed() {
        let html = br#"
            <script>var order=[];</script>
            <script type="module">order.push('inline:'+document.readyState+':'+typeof this);</script>
            <script type="module" src="/ext.js"></script>
            <script type="module" src="/imports.js"></script>
            <script>order.push('classic:'+document.readyState);</script>
            <p id="result">Pending</p>
            <script>
                document.addEventListener('DOMContentLoaded',()=>{
                    document.getElementById('result').textContent=order.join(' ');
                });
            </script>
        "#;
        let resources = BTreeMap::from([
            (
                "/ext.js".into(),
                "export const x=1; order.push('ext:'+x);".into(),
            ),
            (
                "/imports.js".into(),
                "import {y} from './dep.js'; order.push('imports:'+y);".into(),
            ),
        ]);
        let (html, warnings, requested) = execute_with_broker(html, &resources, &BTreeMap::new());
        assert!(
            requested.iter().any(|r| r.target.ends_with("/dep.js")),
            "the missing import should be requested through the broker: {requested:?}"
        );
        assert!(
            html.contains("classic:loading inline:interactive:undefined ext:1"),
            "{html} {warnings:?}"
        );
        assert!(!html.contains("imports:"), "{html}");
        assert!(
            warnings.iter().any(|w| w.contains("Error loading module")),
            "{warnings:?}"
        );
    }

    #[test]
    fn modules_import_only_from_the_prefetched_graph() {
        let html = br#"
            <base href="https://example.test/app/">
            <link rel="modulepreload" href="lib/dep.js">
            <link rel="modulepreload" href="lib/shared.js">
            <script>var out=[];</script>
            <script type="module">
                import {dep} from './lib/dep.js';
                import shared from './lib/shared.js';
                out.push('main:'+dep+':'+shared);
            </script>
            <p id="result">Pending</p>
            <script>document.addEventListener('DOMContentLoaded',()=>{
                document.getElementById('result').textContent=out.join(' ');});</script>
        "#;
        let resources = BTreeMap::from([
            (
                "lib/dep.js".into(),
                "import shared from './shared.js'; export const dep='d'+shared;".into(),
            ),
            ("lib/shared.js".into(), "export default 's';".into()),
        ]);
        let (html, warnings) = execute_resources(html, &resources).unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(html.contains("main:ds:s"), "{html} {warnings:?}");
    }

    #[test]
    fn module_imports_fail_closed_for_missing_bare_cross_scheme_and_cyclic_graphs() {
        for (import, resource) in [
            ("import './missing.js';", None),
            ("import 'bare-package';", None),
            ("import 'data:text/plain,export default 1';", None),
            ("import 'file:///etc/passwd';", None),
            (
                "import './a.js';",
                Some("import './b.js'; export const a=1;"),
            ),
        ] {
            let html = format!(
                r#"<base href="https://example.test/"><link rel="modulepreload" href="a.js">
                <link rel="modulepreload" href="b.js">
                <script>var ran=false;</script>
                <script type="module">{import} ran=true;</script>
                <p id="r"></p>
                <script>document.addEventListener('DOMContentLoaded',()=>{{
                    document.getElementById('r').textContent='ran='+ran;}});</script>"#
            );
            let mut resources = BTreeMap::new();
            if let Some(body) = resource {
                resources.insert("a.js".into(), body.into());
                resources.insert("b.js".into(), "import './a.js'; export const b=2;".into());
            }
            let (out, warnings, requested) =
                execute_with_broker(html.as_bytes(), &resources, &BTreeMap::new());
            // The cyclic case is legal and runs; every other import must not run the module body.
            if resource.is_some() {
                assert!(out.contains("ran=true"), "{import}: {out} {warnings:?}");
            } else {
                assert!(out.contains("ran=false"), "{import}: {out} {warnings:?}");
                assert!(!warnings.is_empty(), "{import}: {warnings:?}");
            }
            // Only a well-formed http(s) address is ever asked of the broker.
            let wants_network = import.contains("./missing.js");
            assert_eq!(
                !requested.is_empty(),
                wants_network,
                "{import}: {requested:?}"
            );
            assert!(
                requested.iter().all(|r| r.target.starts_with("https://")),
                "{requested:?}"
            );
        }
    }

    #[test]
    fn module_graph_respects_script_csp_and_integrity() {
        let html = br#"
            <meta http-equiv="Content-Security-Policy" content="script-src 'unsafe-inline' https://example.test">
            <base href="https://example.test/">
            <link rel="modulepreload" href="https://evil.test/x.js">
            <link rel="modulepreload" href="ok.js" integrity="sha256-AAAA">
            <script>var ran=false;</script>
            <script type="module">import 'https://evil.test/x.js'; ran=true;</script>
            <script type="module">import './ok.js'; ran=true;</script>
            <p id="r"></p>
            <script>document.addEventListener('DOMContentLoaded',()=>{
                document.getElementById('r').textContent='ran='+ran;});</script>
        "#;
        let resources = BTreeMap::from([
            ("https://evil.test/x.js".into(), "export default 1;".into()),
            ("ok.js".into(), "export default 2;".into()),
        ]);
        let (out, warnings) = execute_resources(html, &resources).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("ran=false"), "{out} {warnings:?}");
    }

    #[test]
    fn modules_load_unpreloaded_imports_through_the_broker_and_run_once_they_all_arrive() {
        let html = br#"
            <base href="https://example.test/app/">
            <p id="r">waiting</p>
            <script type="module">
                import {a} from './lib/a.js';
                import {c} from './lib/c.js';
                document.getElementById('r').textContent='graph:'+a+c;
            </script>
        "#;
        let lazy = BTreeMap::from([
            (
                "https://example.test/app/lib/a.js".into(),
                "import {b} from './b.js'; export const a='a'+b;".into(),
            ),
            (
                "https://example.test/app/lib/b.js".into(),
                "export const b='b';".into(),
            ),
            (
                "https://example.test/app/lib/c.js".into(),
                "export const c='c';".into(),
            ),
        ]);
        let (out, warnings, requested) = execute_with_broker(html, &BTreeMap::new(), &lazy);
        assert!(out.contains("graph:abc"), "{out} {warnings:?}");
        let mut targets: Vec<_> = requested.iter().map(|r| r.target.as_str()).collect();
        targets.sort_unstable();
        targets.dedup();
        assert_eq!(
            targets.len(),
            requested.len(),
            "each module is requested once: {requested:?}"
        );
        assert_eq!(targets.len(), 3, "{requested:?}");
        for request in &requested {
            let load = request.script.as_ref().unwrap();
            assert!(
                load.module && request.allow_cors && request.method == "GET",
                "{request:?}"
            );
            assert!(request.id > crate::protocol::SCRIPT_HTTP_IDS, "{request:?}");
        }
    }

    #[test]
    fn a_failed_or_refused_module_load_runs_nothing_and_is_reported() {
        let html = br#"
            <base href="https://example.test/">
            <p id="r">untouched</p>
            <script type="module">
                import './ok.js'; import './gone.js';
                document.getElementById('r').textContent='ran';
            </script>
        "#;
        let lazy = BTreeMap::from([(
            "https://example.test/ok.js".into(),
            "export default 1;".into(),
        )]);
        let (out, warnings, _) = execute_with_broker(html, &BTreeMap::new(), &lazy);
        assert!(out.contains("untouched") && !out.contains(">ran<"), "{out}");
        assert!(
            warnings.iter().any(|w| w.contains("Error loading module")),
            "{warnings:?}"
        );
    }

    #[test]
    fn a_page_that_streams_its_data_in_many_scripts_gets_all_of_it() {
        let page = |count: usize| {
            let mut html = String::from("<p id=out>none</p><script>var parts=0</script>");
            for _ in 0..count {
                html.push_str("<script>parts++;out.textContent=parts+' parts'</script>");
            }
            let (html, warnings) = execute(html.as_bytes()).unwrap();
            (String::from_utf8(html).unwrap(), warnings)
        };
        let (html, warnings) = page(400);
        assert!(html.contains("400 parts"), "{html}");
        assert!(warnings.is_empty(), "{warnings:?}");
        // Beyond the limit the page is told apart from one that ran whole.
        let (html, warnings) = page(MAX_CLASSIC_SCRIPTS + 20);
        assert!(html.contains(&format!("{} parts", MAX_CLASSIC_SCRIPTS - 1)));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("Script limit"));
    }

    #[test]
    fn a_runaway_import_fan_out_is_capped_by_the_per_document_module_budget() {
        let mut body = String::new();
        for n in 0..400 {
            body.push_str(&format!("import './m{n}.js';"));
        }
        let html =
            format!(r#"<base href="https://example.test/"><script type="module">{body}</script>"#);
        let (_, _, requested) =
            execute_with_broker(html.as_bytes(), &BTreeMap::new(), &BTreeMap::new());
        assert!(
            requested.len() <= crate::protocol::MODULE_LOADS_PER_DOCUMENT,
            "{} module requests",
            requested.len()
        );
        assert!(requested
            .iter()
            .all(|r| r.id <= crate::protocol::MODULE_HTTP_LAST_ID));
    }

    #[test]
    fn module_scripts_obey_script_csp_like_classic_scripts() {
        let html = br#"
            <meta http-equiv="Content-Security-Policy" content="script-src 'self'">
            <p id="result">Pending</p>
            <script type="module">document.getElementById('result').textContent='ran';</script>
        "#;
        let (html, warnings) = execute_resources(html, &BTreeMap::new()).unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(!html.contains(">ran<"), "{html}");
        assert!(
            warnings.iter().any(|w| w.contains("blocked by CSP")),
            "{warnings:?}"
        );
    }

    #[test]
    fn startup_ticks_get_the_startup_allowance_and_steady_ticks_do_not() {
        let startup = Duration::from_millis(5000);
        let steady = Duration::from_millis(2000);
        assert_eq!(tick_allowance(0, startup, steady), startup);
        assert_eq!(tick_allowance(STARTUP_TICKS - 1, startup, steady), startup);
        assert_eq!(tick_allowance(STARTUP_TICKS, startup, steady), steady);
        assert_eq!(tick_allowance(u32::MAX, startup, steady), steady);
        // A profile whose startup allowance is not larger keeps its single budget throughout.
        assert_eq!(tick_allowance(0, steady, steady), steady);
        assert_eq!(
            tick_allowance(0, Duration::from_millis(250), steady),
            steady
        );
        // A default profile is unchanged: its startup timeout equals its callback timeout.
        let standard = crate::limits::Limits::default();
        assert_eq!(
            standard.javascript_startup_timeout_ms(),
            standard.javascript_timeout_ms
        );
        // The default expanded profile is the only one that gets more.
        let expanded = crate::limits::Limits::expanded();
        assert!(expanded.javascript_startup_timeout_ms() > expanded.javascript_timeout_ms);
    }

    #[test]
    fn import_maps_let_bare_specifiers_load_through_the_broker() {
        let html = br#"
            <base href="https://example.test/app/">
            <script type="importmap">{"imports":{"lib":"/vendor/lib.js","util/":"/vendor/util/"}}</script>
            <p id="r">waiting</p>
            <script type="module">
                import {lib} from 'lib';
                import {tool} from 'util/tool.js';
                document.getElementById('r').textContent='mapped:'+lib+tool;
            </script>
        "#;
        let lazy = BTreeMap::from([
            (
                "https://example.test/vendor/lib.js".into(),
                "import {dep} from './dep.js'; export const lib='L'+dep;".into(),
            ),
            (
                "https://example.test/vendor/dep.js".into(),
                "export const dep='D';".into(),
            ),
            (
                "https://example.test/vendor/util/tool.js".into(),
                "export const tool='T';".into(),
            ),
        ]);
        let (out, warnings, requested) = execute_with_broker(html, &BTreeMap::new(), &lazy);
        assert!(out.contains("mapped:LDT"), "{out} {warnings:?}");
        assert!(requested
            .iter()
            .all(|r| r.target.starts_with("https://example.test/vendor/")));
    }

    #[test]
    fn classic_scripts_use_their_own_referrers_and_dynamic_targets_are_mapped_once() {
        let html = br#"
            <base href="https://example.test/app/">
            <script type="importmap">{
              "imports":{"./original.js":"./mapped.js","./mapped.js":"/must-not-run.js"},
              "scopes":{"/features/":{"lib":"/feature.js"}}
            }</script>
            <p id="r">waiting</p>
            <script src="/features/classic.js"></script>
            <script>
                Promise.all([external,import('./original.js')]).then(([a,b])=>{
                    document.getElementById("r").textContent=a.default+'+'+b.default;
                });
            </script>
        "#;
        let resources = BTreeMap::from([(
            "/features/classic.js".into(),
            "globalThis.external=import('lib');".into(),
        )]);
        let lazy = BTreeMap::from([
            (
                "https://example.test/feature.js".into(),
                "export default 'FEATURE'".into(),
            ),
            (
                "https://example.test/app/mapped.js".into(),
                "export default 'MAPPED'".into(),
            ),
        ]);
        let (out, warnings, requests) = execute_with_broker(html, &resources, &lazy);
        assert!(
            out.contains("FEATURE+MAPPED"),
            "{out} {warnings:?} {requests:?}"
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(requests.len(), 2);
        assert!(requests.iter().all(|r| lazy.contains_key(&r.target)));
    }

    #[test]
    fn dynamic_imports_wait_for_the_broker_and_resolve_to_one_shared_namespace() {
        let html = br#"
            <base href="https://example.test/app/">
            <script type="importmap">{"imports":{"panel":"/lib/panel.js"}}</script>
            <p id="r">waiting</p>
            <script type="module">
                const out=document.getElementById('r');
                const name='pan'+'el';
                setTimeout(async()=>{
                    const [a,b]=await Promise.all([import(name),import('https://example.test/lib/panel.js')]);
                    const c=await import(name);
                    out.textContent='loaded:'+a.label+':'+(a===b && b===c)+':'+a.runs()+':'+a.address+':'+('then' in a);
                },0);
            </script>
        "#;
        let lazy = BTreeMap::from([
            (
                "https://example.test/lib/panel.js".into(),
                "import {deep} from './deep.js';globalThis.count=(globalThis.count||0)+1;export const label='L'+deep,runs=()=>count,address=import.meta.url;".into(),
            ),
            (
                "https://example.test/lib/deep.js".into(),
                "export const deep='D';".into(),
            ),
        ]);
        let (out, warnings, requested) = execute_with_broker(html, &BTreeMap::new(), &lazy);
        assert!(
            out.contains("loaded:LD:true:1:https://example.test/lib/panel.js:false"),
            "{out} {warnings:?}"
        );
        assert_eq!(requested.len(), 2, "each address is asked for once");
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn modules_written_into_their_address_run_when_the_policy_allows_them() {
        let page = r#"<p id="r">waiting</p><script type="module">
            import {one} from "data:text/javascript,export%20const%20one%3D'1'%3B";
            const said=[one];
            const load=async address=>{try{said.push((await import(address)).default);}catch{said.push('refused');}};
            await load('data:text/javascript;charset=utf-8;base64,ZXhwb3J0IGRlZmF1bHQgJ3R3byc7');
            await load('data:text/plain,export default 3');
            await load("data:text/javascript,import './near.js';export default 4");
            await load('data:text/javascript,not a script(');
            document.getElementById('r').textContent=said.join(' ');
            </script>"#;
        let run = |headers: &[String]| {
            let mut session = Session::new_policy(
                page.as_bytes(),
                &Default::default(),
                "https://page.invalid/",
                headers,
                &Default::default(),
            )
            .unwrap();
            for step in 1..=8 {
                session.tick(step * 100).unwrap();
                assert!(session.take_script_http().unwrap().is_none());
            }
            let out = session.snapshot().unwrap();
            crate::engine::render(&out, 80).unwrap().text()
        };
        let out = run(&[]);
        assert!(out.contains("1 two refused refused refused"), "{out}");
        assert!(run(&["script-src 'unsafe-inline'".into()]).contains("waiting"));
        assert!(run(&["script-src 'unsafe-inline' data:".into()]).contains("1 two"));
    }
    #[test]
    fn a_module_script_that_a_script_adds_runs_with_its_imports_and_fires_load_or_error() {
        let html = br#"
            <base href="https://example.test/app/">
            <p id="r">waiting</p>
            <script>
                const seen=[],out=document.getElementById('r');
                onerror=message=>{seen.push('window error');show();return true;};
                const show=()=>{out.textContent=seen.slice().sort().join(', ');};
                function add(src,type,integrity){
                    const script=document.createElement('script');script.type=type;script.async=true;
                    if(integrity)script.integrity=integrity;
                    script.onload=()=>{seen.push('load '+src);show();};
                    script.onerror=()=>{seen.push('error '+src);show();};
                    script.src=src;document.head.appendChild(script);
                }
                add('entry.js','module');add('entry.js#again','Module');add('gone.js','module');
                add('throws.js','module');add('entry.js','module','sha256-AAAA');add('http://[bad','module');
                add('data.json','application/json');
            </script>
        "#;
        let at = |name: &str| format!("https://example.test/app/{name}");
        let lazy = BTreeMap::from([
            (
                at("entry.js"),
                "import {deep} from './deep.js';globalThis.runs=(globalThis.runs||0)+1;seen.push('ran '+deep+runs+(document.currentScript===null)+(this===undefined));show();".into(),
            ),
            (at("deep.js"), "export const deep='D';".into()),
            (at("throws.js"), "throw new Error('no');".into()),
        ]);
        let (out, warnings, requested) = execute_with_broker(html, &BTreeMap::new(), &lazy);
        assert!(
            out.contains(
                "error entry.js, error gone.js, error http://[bad, load entry.js, \
                 load entry.js#again, load throws.js, ran D1truetrue, window error"
            ),
            "{out} {warnings:?}"
        );
        assert_eq!(requested.len(), 4, "{requested:?}");
        // Without a handler the reader learns why the module stopped.
        let html = br#"<base href="https://example.test/app/"><p>x</p><script>
            const s=document.createElement('script');s.type='module';s.src='late.js';document.head.append(s);
        </script>"#;
        let lazy = BTreeMap::from([(at("late.js"), "await 0;missing();".into())]);
        let (_, warnings, _) = execute_with_broker(html, &BTreeMap::new(), &lazy);
        assert!(
            warnings
                .iter()
                .any(|w| w.starts_with("Module script: ") && w.contains("missing")),
            "{warnings:?}"
        );
    }

    #[test]
    fn dynamic_imports_reject_for_refused_broken_and_unmapped_modules() {
        let html = br#"
            <base href="https://example.test/">
            <p id="r">waiting</p>
            <script type="module">
                const seen=[];
                const attempt=name=>import(name).then(()=>seen.push('LEAKED'),error=>seen.push(error.name));
                // Sequential, so the order below is the order of the calls.
                for(const name of ['./missing.js','./missing.js','./needs-missing.js','./syntax.js','./throws.js','bare','file:///etc/passwd'])await attempt(name);
                document.getElementById('r').textContent=seen.join('|');
            </script>
        "#;
        let lazy = BTreeMap::from([
            (
                "https://example.test/needs-missing.js".into(),
                "import './gone.js'; document.body.textContent='LEAKED';".into(),
            ),
            (
                "https://example.test/syntax.js".into(),
                "export const = 1;".into(),
            ),
            (
                "https://example.test/throws.js".into(),
                "throw new RangeError('module failed');".into(),
            ),
        ]);
        let (out, warnings, requested) = execute_with_broker(html, &BTreeMap::new(), &lazy);
        assert!(!out.contains("LEAKED"), "{out}");
        assert!(
            out.contains("SyntaxError|RangeError|"),
            "{out} {warnings:?}"
        );
        assert_eq!(
            out.split("<p").nth(1).unwrap().matches('|').count(),
            6,
            "{out}"
        );
        assert!(
            requested
                .iter()
                .all(|request| request.target.starts_with("https://example.test/")),
            "{requested:?}"
        );
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn unmapped_bare_specifiers_and_bad_import_maps_still_fail_closed() {
        let unmapped = br#"
            <script type="importmap">{"imports":{"known":"/vendor/known.js"}}</script>
            <p id="r">waiting</p>
            <script type="module">import 'other'; document.getElementById('r').textContent='LEAKED';</script>
        "#;
        let (out, _, requested) = execute_with_broker(unmapped, &BTreeMap::new(), &BTreeMap::new());
        assert!(
            !out.contains("LEAKED") && requested.is_empty(),
            "{out} {requested:?}"
        );

        let invalid = br#"
            <script type="importmap">{"imports": nope}</script>
            <p id="r">waiting</p>
            <script type="module">import 'known'; document.getElementById('r').textContent='LEAKED';</script>
        "#;
        let (out, warnings, requested) =
            execute_with_broker(invalid, &BTreeMap::new(), &BTreeMap::new());
        assert!(
            !out.contains("LEAKED") && requested.is_empty(),
            "{out} {requested:?}"
        );
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("Import map is not valid JSON")),
            "{warnings:?}"
        );

        // A map may only point at http(s): a file target is dropped, so the import fails closed.
        let file = br#"
            <script type="importmap">{"imports":{"known":"file:///etc/passwd"}}</script>
            <p id="r">waiting</p>
            <script type="module">import 'known'; document.getElementById('r').textContent='LEAKED';</script>
        "#;
        let (out, _, requested) = execute_with_broker(file, &BTreeMap::new(), &BTreeMap::new());
        assert!(
            !out.contains("LEAKED") && requested.is_empty(),
            "{out} {requested:?}"
        );
    }

    #[test]
    fn an_import_map_obeys_the_page_script_csp() {
        let open = br#"
            <script type="importmap">{"imports":{"known":"/vendor/known.js"}}</script>
            <p id="r">waiting</p>
        "#;
        let (_, warnings) = execute_resources(open, &BTreeMap::new()).unwrap();
        assert!(
            !warnings.iter().any(|w| w.contains("Import map")),
            "{warnings:?}"
        );
        let blocked = br#"
            <meta http-equiv="Content-Security-Policy" content="script-src 'self'">
            <script type="importmap">{"imports":{"known":"/vendor/known.js"}}</script>
            <p id="r">waiting</p>
        "#;
        let (_, warnings) = execute_resources(blocked, &BTreeMap::new()).unwrap();
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("Import map blocked by CSP")),
            "{warnings:?}"
        );
    }

    #[test]
    fn scripts_for_browsers_without_modules_never_run() {
        let html = br#"
            <p id="result"></p>
            <script>const say=text=>{document.getElementById('result').textContent+=text+' ';};</script>
            <script type="module">say('module');</script>
            <script nomodule>say('fallback');</script>
            <script nomodule src="/old.js"></script>
            <script type="module" nomodule>say('still-module');</script>
            <script type=" Text/JavaScript ">say('spaced');</script>
            <script type="text/ecmascript">say('named');</script>
            <script language="JavaScript">say('language');</script>
            <script type="text/template">say('template');</script>
            <script type="text/javascript2.0">say('unknown');</script>
            <script>
                for(const [text,change] of [['made-old',s=>{s.noModule=true;}],['made-new',()=>{}],['made-upper',s=>{s.type='TEXT/JAVASCRIPT';}],['made-data',s=>{s.type='text/x-data';}]]){
                    const made=document.createElement('script');made.textContent='say("'+text+'")';change(made);document.head.append(made);
                }
                const old=document.createElement('script');old.noModule=true;old.src='/old.js';document.head.append(old);
            </script>
        "#;
        let resources = BTreeMap::from([("/old.js".into(), "say('fallback-file');".into())]);
        let (html, warnings) = execute_resources(html, &resources).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let html = String::from_utf8(html).unwrap();
        assert!(
            html.contains(">spaced named language made-new made-upper module still-module <"),
            "{html}"
        );
    }

    #[test]
    fn deferred_classic_scripts_run_in_order_after_interactive_and_before_dom_content_loaded() {
        let html = br#"
            <script>const order=[];</script>
            <script id="one" src="/deferred.js" defer></script>
            <script defer>order.push(document.readyState);</script>
            <script src="/async.js" async defer></script>
            <script id="two" src="/deferred.js" defer></script>
            <p id="result">Pending</p>
            <script>
                document.addEventListener('readystatechange',()=>{
                    if(document.readyState==='interactive')Promise.resolve().then(()=>order.push('ready'));
                });
                document.addEventListener('DOMContentLoaded',()=>{
                    document.getElementById('result').textContent=order.join(' ');
                });
            </script>
        "#;
        let resources = BTreeMap::from([
            (
                "/deferred.js".into(),
                "order.push(document.currentScript.id+':'+document.readyState);".into(),
            ),
            (
                "/async.js".into(),
                "order.push('async:'+document.readyState);".into(),
            ),
        ]);
        let (html, warnings) = execute_resources(html, &resources).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(String::from_utf8(html)
            .unwrap()
            .contains("loading async:loading ready one:interactive two:interactive"));
    }

    #[test]
    fn repeated_external_script_bodies_execute_for_each_admitted_element() {
        let html = br#"
            <p id="counter">initial</p>
            <script id="first">let calls=0;const seen=[];seen.push(document.currentScript.id);</script>
            <script type="application/json">{"data":true}</script>
            <script id="second" src="/counter.js"></script>
            <script>if(calls!==1)throw Error('first external script did not run');</script>
            <script id="third" src="/counter.js"></script>
            <script>
                if(seen.join(',')!=='first,second,third')throw Error('incorrect script identity');
                document.getElementById('counter').textContent='Script calls '+calls;
            </script>
        "#;
        let resources = BTreeMap::from([(
            "/counter.js".into(),
            "{calls++;const running=document.currentScript;if(!(running instanceof HTMLScriptElement) || running.src!=='https://metis.invalid/counter.js')throw Error('missing external script element');seen.push(running.id);}"
                .into(),
        )]);
        let (html, warnings) = execute_resources(html, &resources).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(crate::engine::render(&html, 80)
            .unwrap()
            .text()
            .contains("Script calls 2"));
    }
    #[test]
    fn csp_nonce_and_eval_lockdown_are_enforced_in_vm() {
        let html=b"<p id='result'>initial</p><script>document.getElementById('result').textContent='bad';</script><script nonce='trusted'>try{(function(){}).constructor(\"document.title='escaped'\")();}catch(e){if(!/A/.test(Function.prototype.toString.call(class A{}))||!((()=>{}) instanceof Function)||!(e instanceof EvalError))throw e;document.getElementById('result').textContent='nonce allowed and eval blocked';}</script>";
        let session = Session::new_policy(
            html,
            &Default::default(),
            "https://example.com/",
            &["script-src 'nonce-trusted'".into()],
            &Default::default(),
        )
        .unwrap();
        let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
        assert!(page.text().contains("nonce allowed and eval blocked"));
        assert_ne!(page.title, "escaped");
        assert!(!session.warnings.is_empty());
    }
    #[test]
    fn expanded_mode_accepts_a_large_valid_call_frame_and_bounds_recursion() {
        let parameters = (0..20_000)
            .map(|i| format!("a{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let source=format!("<p id='result'>before</p><script>function large({parameters}){{return 'Large call frame executed'}}document.getElementById('result').textContent=large();</script>");
        let limits = crate::limits::Limits::expanded();
        let session = Session::new_policy(
            source.as_bytes(),
            &Default::default(),
            "https://fixture.invalid/",
            &[],
            &limits,
        )
        .unwrap();
        assert!(session.warnings.is_empty(), "{:?}", session.warnings);
        assert!(crate::engine::render(&session.snapshot().unwrap(), 80)
            .unwrap()
            .text()
            .contains("Large call frame executed"));
        let source=br#"<p id='result'>before</p><script>function recurse(){return 1+recurse()}try{recurse()}catch(error){if(!String(error.message).toLowerCase().includes('stack'))throw error;document.getElementById('result').textContent='Stack bound recovered'}</script>"#;
        for limits in [
            crate::limits::Limits::default(),
            crate::limits::Limits::expanded(),
        ] {
            let session = Session::new_policy(
                source,
                &Default::default(),
                "https://fixture.invalid/",
                &[],
                &limits,
            )
            .unwrap();
            assert!(session.warnings.is_empty(), "{:?}", session.warnings);
            assert!(crate::engine::render(&session.snapshot().unwrap(), 80)
                .unwrap()
                .text()
                .contains("Stack bound recovered"));
        }
    }
    #[test]
    fn infinite_loop_is_interrupted() {
        let start = Instant::now();
        assert!(execute(b"<script>while(true){}</script>").is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
