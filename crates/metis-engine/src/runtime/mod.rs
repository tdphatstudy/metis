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

mod bootstrap;
mod computed_style;
mod cpu_budget;
mod fragment_parser;
mod modules;
mod url_parser;

const MAX_CLASSIC_SCRIPTS: usize = 100;

type BuildContext = (
    usize,
    Option<crate::protocol::NavigationTiming>,
    Option<(String, url::Url)>,
    Rc<modules::Shared>,
    Option<Warm>,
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

#[derive(Default, Serialize, Deserialize)]
struct DomNode {
    tag: String,
    #[serde(default)]
    namespace: Option<String>,
    #[serde(default)]
    prefix: Option<String>,
    #[serde(default)]
    node_id: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shadow_scope: Option<usize>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    clickable: bool,
    #[serde(default)]
    text: String,
    #[serde(default)]
    attrs: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    attribute_namespaces: BTreeMap<String, (String, String)>,
    #[serde(default)]
    children: Vec<DomNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    template_content: Option<Box<DomNode>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    computed_rules: Vec<computed_style::FontRule>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    admitted_inline_style: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initial_script: Option<usize>,
}
fn from_node(
    node: NodeRef<'_, Node>,
    depth: usize,
    count: &mut usize,
    styles: &mut computed_style::Styles<'_>,
    script_indices: &HashMap<NodeId, usize>,
) -> Result<DomNode> {
    *count += 1;
    if depth > 256 || *count > crate::engine::MAX_NODES {
        bail!("DOM complexity limit exceeded");
    }
    let mut result = DomNode::default();
    match node.value() {
        Node::Text(text) => {
            result.tag = "#text".into();
            result.text = text.to_string();
        }
        Node::Element(el) => {
            result.tag = el.name().into();
            if el.name() == "script" {
                result.initial_script = script_indices.get(&node.id()).copied();
            }
            result.namespace = Some(el.name.ns.to_string());
            result.prefix = el.name.prefix.as_ref().map(ToString::to_string);
            if let Some(element) = scraper::ElementRef::wrap(node) {
                if matches!(el.name(), "style" | "link") {
                    result.computed_rules = styles.rules(element);
                }
            }
            result.admitted_inline_style = !styles.unrestricted_inline
                && el
                    .attr("style")
                    .is_some_and(|text| styles.policy.inline(text, false, true, None));
            for (name, value) in &el.attrs {
                let local: &str = name.local.as_ref();
                if local == "data-metis-node-id" {
                    continue;
                }
                let qualified = name
                    .prefix
                    .as_ref()
                    .map_or_else(|| local.to_owned(), |prefix| format!("{prefix}:{local}"));
                if !name.ns.is_empty() {
                    result
                        .attribute_namespaces
                        .insert(qualified.clone(), (name.ns.to_string(), local.to_owned()));
                }
                result.attrs.insert(qualified, value.to_string());
            }
        }
        Node::Document => result.tag = "#document".into(),
        Node::Fragment => result.tag = "#document-fragment".into(),
        Node::Comment(comment) => {
            result.tag = "#comment".into();
            result.text = comment.to_string();
        }
        Node::Doctype(doctype) => {
            result.tag = "#doctype".into();
            result.text = doctype.name.to_string();
            result
                .attrs
                .insert("publicId".into(), doctype.public_id.to_string());
            result
                .attrs
                .insert("systemId".into(), doctype.system_id.to_string());
        }
        Node::ProcessingInstruction(instruction) => {
            result.tag = "#processing-instruction".into();
            result.text = instruction.data.to_string();
            result
                .attrs
                .insert("target".into(), instruction.target.to_string());
        }
    }
    for child in node.children() {
        let converted = from_node(child, depth + 1, count, styles, script_indices)?;
        if result.tag == "template"
            && result.namespace.as_deref() == Some("http://www.w3.org/1999/xhtml")
            && matches!(child.value(), Node::Fragment)
        {
            result.template_content = Some(Box::new(converted));
        } else {
            result.children.push(converted);
        }
    }
    Ok(result)
}
fn push_bounded(out: &mut String, text: &str, limit: usize) -> Result<()> {
    if text.len() > limit.saturating_sub(out.len()) {
        bail!("Mutated HTML exceeds limits");
    }
    out.push_str(text);
    Ok(())
}
fn push_escaped(out: &mut String, text: &str, limit: usize) -> Result<()> {
    let mut start = 0;
    for (index, token) in text.match_indices(['&', '<', '>', '"']) {
        let escaped = match token {
            "&" => "&amp;",
            "<" => "&lt;",
            ">" => "&gt;",
            _ => "&quot;",
        };
        push_bounded(out, &text[start..index], limit)?;
        push_bounded(out, escaped, limit)?;
        start = index + 1;
    }
    push_bounded(out, &text[start..], limit)
}
// Unprefixed STYLE can reparse as HTML RAWTEXT or as foreign text, depending
// on its output ancestry. Collect text before escaping markup delimiters,
// including delimiters split across text nodes.
fn style_text(
    node: &DomNode,
    out: &mut String,
    depth: usize,
    count: &mut usize,
    limit: usize,
) -> Result<()> {
    *count += 1;
    if depth > 256 || *count > crate::engine::MAX_NODES {
        bail!("Mutated style exceeds limits");
    }
    if matches!(node.tag.as_str(), "#text" | "#cdata-section") {
        if out.len().saturating_add(node.text.len()) > limit {
            bail!("Mutated style exceeds limits");
        }
        out.push_str(&node.text);
    } else if node.tag != "#comment" {
        for child in &node.children {
            style_text(child, out, depth + 1, count, limit)?;
        }
    }
    Ok(())
}
// The VM emits preorder rows so JSON nesting does not consume the DOM depth
// budget. The worker validates the shape before building the render tree.
#[derive(Deserialize)]
struct SnapshotRow {
    node: DomNode,
    child_count: usize,
}

fn decode_snapshot(rows: Vec<SnapshotRow>) -> Result<DomNode> {
    fn read(rows: &mut std::vec::IntoIter<SnapshotRow>, depth: usize) -> Result<DomNode> {
        if depth > 256 {
            bail!("Mutated DOM exceeds depth limit");
        }
        let SnapshotRow {
            mut node,
            child_count,
        } = rows.next().context("Missing snapshot node")?;
        if child_count > rows.len() || !node.children.is_empty() || node.template_content.is_some()
        {
            bail!("Invalid snapshot node");
        }
        for _ in 0..child_count {
            node.children.push(read(rows, depth + 1)?);
        }
        Ok(node)
    }

    if rows.len() > crate::engine::MAX_NODES {
        bail!("Mutated DOM exceeds node limit");
    }
    let mut rows = rows.into_iter();
    let root = read(&mut rows, 0)?;
    if rows.len() != 0 {
        bail!("Extra snapshot nodes");
    }
    Ok(root)
}

fn to_html(
    node: &DomNode,
    out: &mut String,
    depth: usize,
    count: &mut usize,
    limit: usize,
) -> Result<()> {
    *count += 1;
    if depth > 256 || *count > crate::engine::MAX_NODES || out.len() > limit {
        bail!("Mutated DOM exceeds limits");
    }
    if node.tag == "script" {
        return Ok(());
    }
    if matches!(node.tag.as_str(), "#text" | "#cdata-section") {
        return push_escaped(out, &node.text, limit);
    }
    let is_element = !node.tag.starts_with('#');
    let qualified_name = node
        .prefix
        .as_ref()
        .map(|prefix| format!("{prefix}:{}", node.tag))
        .unwrap_or_else(|| node.tag.clone());
    if is_element {
        if qualified_name.is_empty()
            || !qualified_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b':'))
        {
            bail!("Invalid DOM tag");
        }
        out.push('<');
        out.push_str(&qualified_name);
        if node.node_id > 0 {
            out.push_str(&format!(" data-metis-node-id=\"{}\"", node.node_id));
        }
        if let Some(scope) = node.shadow_scope {
            if !(1..=crate::engine::MAX_NODES).contains(&scope) {
                bail!("Invalid shadow scope");
            }
            out.push_str(&format!(" data-metis-scope=\"{scope}\""));
        }
        if node.clickable {
            out.push_str(" data-metis-click");
        }
        for (key, value) in &node.attrs {
            if key == "data-metis-node-id"
                || key == "data-metis-click"
                || key.eq_ignore_ascii_case("data-metis-scope")
                || (node.attribute_namespaces.contains_key(key) && !key.contains(':'))
            {
                continue;
            }
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
            {
                continue;
            }
            out.push(' ');
            out.push_str(key);
            out.push_str("=\"");
            push_escaped(out, value, limit)?;
            out.push('"');
        }
        out.push('>');
    }
    if qualified_name.eq_ignore_ascii_case("style") {
        let mut text = String::new();
        for child in &node.children {
            style_text(child, &mut text, depth + 1, count, limit)?;
        }
        for ch in text.chars() {
            if ch == '<' {
                // A CSS escape preserves '<' inside CSS strings and prevents
                // markup creation in either HTML RAWTEXT or foreign text. This
                // also protects HTML STYLE nodes moved below SVG: their stored
                // namespace alone does not determine the HTML parser context.
                out.push_str("\\3c ");
            } else {
                out.push(ch);
            }
            if out.len() > limit {
                bail!("Mutated style exceeds limits");
            }
        }
    } else {
        for child in &node.children {
            to_html(child, out, depth + 1, count, limit)?;
        }
        // Template contents stay in the VM. The bridge counts them in its
        // depth and node limits before discarding their content for layout.
    }
    if is_element
        && !matches!(
            qualified_name.as_str(),
            "area"
                | "base"
                | "br"
                | "col"
                | "embed"
                | "hr"
                | "img"
                | "input"
                | "link"
                | "meta"
                | "param"
                | "source"
                | "track"
                | "wbr"
        )
    {
        out.push_str("</");
        out.push_str(&qualified_name);
        out.push('>');
    }
    Ok(())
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

/// A runtime with the built-in libraries already compiled, made before the document it will
/// serve is known. Nothing from a page goes in: the libraries are fixed build-time sources, and
/// the document's own data, limits check and scripts are admitted afterwards exactly as for a
/// cold start. It is used only when the limits that shaped it equal the document's.
struct Warm {
    build_dom: rquickjs::Persistent<rquickjs::Function<'static>>,
    context: rquickjs::Context,
    runtime: rquickjs::Runtime,
    deadline: Rc<Cell<Instant>>,
    promise_rejections: Rc<PromiseRejections>,
    modules: Rc<modules::Shared>,
    key: (crate::limits::ResourceMode, usize, u64),
}
fn warm_key(limits: &crate::limits::Limits) -> (crate::limits::ResourceMode, usize, u64) {
    (
        limits.mode,
        limits.javascript_memory_mb,
        limits.javascript_timeout_ms,
    )
}
thread_local! {
    static WARM: RefCell<Option<Warm>> = const { RefCell::new(None) };
    #[cfg(test)]
    static WARM_HITS: Cell<usize> = const { Cell::new(0) };
}
/// Compile the built-in libraries now so that the next document on this thread starts without
/// doing it. A second call replaces the first; a failure leaves nothing behind.
pub fn prepare(limits: &crate::limits::Limits) -> Result<()> {
    limits.validate()?;
    #[cfg(test)]
    let _test_vm = isolate_test_vm();
    let warm = Warm::new(limits, Rc::new(modules::Shared::default()))?;
    WARM.with(|slot| *slot.borrow_mut() = Some(warm));
    Ok(())
}
/// Drop a prepared runtime that no document will use, so that it does not hold its memory.
pub fn discard_prepared() {
    WARM.with(|slot| slot.borrow_mut().take());
}
/// The prepared runtime, if there is one made under the same limits. Anything else is dropped.
fn take_warm(limits: &crate::limits::Limits) -> Option<Warm> {
    let warm = WARM.with(|slot| slot.borrow_mut().take())?;
    let hit = warm.key == warm_key(limits);
    #[cfg(test)]
    if hit {
        WARM_HITS.with(|hits| hits.set(hits.get() + 1));
    }
    hit.then_some(warm)
}
impl Warm {
    fn new(limits: &crate::limits::Limits, modules: Rc<modules::Shared>) -> Result<Self> {
        let runtime = rquickjs::Runtime::new().context("JavaScript runtime allocation failed")?;
        let heap_limit = limits.javascript_memory_mb * 1024 * 1024;
        runtime.set_memory_limit(heap_limit);
        let promise_rejections = Rc::new(PromiseRejections::default());
        let tracker = Rc::downgrade(&promise_rejections);
        runtime.set_host_promise_rejection_tracker(Some(Box::new(
            move |ctx, promise, reason, handled| {
                let Some(rejections) = tracker.upgrade() else {
                    return;
                };
                let promise = rquickjs::Persistent::save(&ctx, promise);
                let mut pending = rejections.borrow_mut();
                if handled {
                    if let Some(index) = pending
                        .iter()
                        .position(|(queued, _, handled)| !*handled && *queued == promise)
                    {
                        pending.remove(index);
                        return;
                    }
                }
                if pending.len() < 64 {
                    pending.push((promise, rquickjs::Persistent::save(&ctx, reason), handled));
                }
            },
        )));
        // The stack ceiling, module loader and CPU interrupt belong to the runtime, not to a page.
        runtime.set_max_stack_size(limits.mode.javascript_stack_bytes());
        runtime.set_loader(ModuleResolver(modules.clone()), ModuleSet(modules.clone()));
        let deadline = Rc::new(Cell::new(Instant::now()));
        let budget = Duration::from_millis(limits.javascript_timeout_ms);
        cpu_budget::arm(&deadline, budget);
        let interrupt = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || cpu_budget::overdue(&interrupt))));
        let context =
            rquickjs::Context::full(&runtime).context("JavaScript context allocation failed")?;
        let build_dom = context.with(|ctx| -> Result<_> {
            let build_dom = bootstrap::install(&ctx, &deadline, budget)?;
            Ok(rquickjs::Persistent::save(&ctx, build_dom))
        })?;
        Ok(Self {
            build_dom,
            context,
            runtime,
            deadline,
            promise_rejections,
            modules,
            key: warm_key(limits),
        })
    }
}

/// Owns the VM and bridge across events. Persistent values drop before context/runtime.
pub struct Session {
    bridge: rquickjs::Persistent<rquickjs::Object<'static>>,
    promise_rejections: Rc<PromiseRejections>,
    context: rquickjs::Context,
    _runtime: rquickjs::Runtime,
    deadline: Rc<Cell<Instant>>,
    pub warnings: Vec<String>,
    budget: Duration,
    /// Allowance for evaluating a large script chunk, the same as the first
    /// scripts of a document get.
    /// What one application-sized script or module may use to compile and run.
    large_script_budget: Duration,
    /// What a background tick may use while the page is still starting up.
    startup_tick_budget: Duration,
    ticks_run: u32,
    snapshot_limit: usize,
    gc_threshold: Option<usize>,
    background_heap_recovered: bool,
    /// Module graph: sources, misses and the broker requests still to make.
    graph: modules::Graph,
    /// Serialized DOM and the tree/attribute/text version it was taken at, so
    /// idle background ticks do not re-serialize an unchanged document.
    snapshot_cache: RefCell<Option<(f64, Rc<Vec<u8>>)>>,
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
        Self::new_document_with_styles(
            html,
            crate::css_import::Sources {
                raw: resources,
                expanded: &BTreeMap::new(),
            },
            base,
            headers,
            limits,
            columns,
            timing,
        )
    }
    pub fn new_document_with_styles(
        html: &[u8],
        sources: crate::css_import::Sources<'_>,
        base: &str,
        headers: &[String],
        limits: &crate::limits::Limits,
        columns: usize,
        timing: Option<crate::protocol::NavigationTiming>,
    ) -> Result<Self> {
        let resources = sources.raw;
        let expanded = sources.expanded;
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        if html.len() > limits.page_bytes.min(limits.mode.page_bytes_ceiling()) {
            bail!("HTML exceeds input limit");
        }
        let document = Html::parse_document(&String::from_utf8_lossy(html));
        let values = crate::csp::combined(&document, headers)?;
        let policy = crate::csp::Policy::new(base, &values);
        let document_url = url::Url::parse(base)?;
        let admitted_base = document
            .select(&Selector::parse("base[href]").expect("static selector"))
            .find(|node| crate::html_tree::active(*node))
            .and_then(|node| node.value().attr("href"))
            .and_then(|href| {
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
        let has_nomodule = document
            .select(&Selector::parse("script[nomodule]").expect("static selector"))
            .any(|node| crate::html_tree::active(node));
        for script in document
            .select(&Selector::parse("script").expect("static selector"))
            .filter(|node| crate::html_tree::active(*node))
        {
            let kind = script.value().attr("type").unwrap_or("");
            let module = kind.eq_ignore_ascii_case("module");
            if !module && !matches!(kind, "" | "text/javascript" | "application/javascript") {
                continue;
            }
            // A page that ships a `nomodule` fallback keeps
            // using that fallback instead of running both.
            if module && has_nomodule {
                continue;
            }
            if module {
                inline_modules += 1;
            }
            let attrs = script.value();
            let src = attrs.attr("src");
            let source = if let Some(src) = src {
                let allowed = resource_base.join(src).is_ok_and(|u| {
                    policy.resource_integrity(
                        &u,
                        true,
                        attrs.attr("nonce"),
                        attrs.attr("integrity"),
                    )
                });
                resources
                    .get(src)
                    .filter(|body| {
                        allowed
                            && attrs
                                .attr("integrity")
                                .is_none_or(|s| crate::csp::integrity_matches(s, body))
                    })
                    .map(|body| Cow::Borrowed(body.as_str()))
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
                    continue;
                }
                executable += 1;
            } else {
                warnings.push("External script unavailable or blocked".into());
                if unavailable == MAX_CLASSIC_SCRIPTS {
                    continue;
                }
                unavailable += 1;
            }
            let slot = scripts.len() + 1;
            script_indices.insert(script.id(), slot);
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
                // Entry modules are named by their absolute address, so an `import` of the same
                // address finds the declared module instead of declaring it twice.
                module: module.then(|| {
                    src.and_then(|src| resource_base.join(src).ok())
                        .map_or_else(
                            || format!("{}#metis-inline-module-{inline_modules}", resource_base),
                            |url| url.to_string(),
                        )
                }),
            });
        }
        scripts.sort_by_key(|script| script.deferred);
        // Seed the module graph before requesting missing imports from the broker.
        let sources =
            Selector::parse("script[src], link[rel~=modulepreload]").expect("static selector");
        for node in document
            .select(&sources)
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
                resources,
                expanded,
                unrestricted_inline: policy.unrestricted_style_attributes(),
                remaining_rules: 2048,
                remaining_bytes: 262144,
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
            (columns, timing, admitted_base, modules, warm),
        )
    }

    fn build(
        mut dom: DomNode,
        scripts: Vec<ClassicScript<'_>>,
        mut warnings: Vec<String>,
        policy: crate::csp::Policy,
        limits: &crate::limits::Limits,
        document_url: &str,
        (columns, timing, admitted_base, modules, warm): BuildContext,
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
            context,
            runtime,
            deadline,
            promise_rejections,
            ..
        } = warm.map_or_else(|| Warm::new(limits, modules.clone()), Ok)?;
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
                .set("__metisViewportColumns", columns.clamp(10, 240))?;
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
            let initial_tree = serde_json::to_string(&dom)?;
            drop(dom);
            ctx.globals().set("__metisInput", initial_tree)?;
            ctx.globals().set(
                "__metisEnvironment",
                serde_json::to_string(&crate::environment::navigator())?,
            )?;
            let bridge = build_dom.call::<_, rquickjs::Object>(());
            if bridge.is_err() {
                ctx.catch();
                Self::ensure_budget(&deadline).context("DOM bootstrap failed")?;
            }
            let bridge = bridge.context("DOM bootstrap failed")?;
            if !policy.eval() {
                ctx.eval::<(), _>(include_str!("lockdown.js"))
                    .context("CSP lockdown failed")?;
            }
            let emit_script_error: rquickjs::Function = bridge.get("emitScriptError")?;
            let script_state: rquickjs::Object = bridge.get("scriptState")?;
            let script_event: rquickjs::Function = bridge.get("scriptEvent")?;
            let notify_script = |slot, event: &str| -> Result<()> {
                script_event.call::<_, ()>((slot, event))?;
                for _ in 0..100 {
                    if !ctx.execute_pending_job() {
                        break;
                    }
                }
                Self::ensure_budget(&deadline)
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
                    for _ in 0..100 {
                        if !ctx.execute_pending_job() {
                            break;
                        }
                    }
                    Self::ensure_budget(&deadline)?;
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
                            warnings.push(format!("Script {index}: {detail}"));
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
                for _ in 0..100 {
                    if !ctx.execute_pending_job() {
                        break;
                    }
                }
                script_state.set("index", 0)?;
                if cpu_budget::overdue(&deadline) {
                    bail!("JavaScript execution deadline exceeded (script {index} microtasks)");
                }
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
                for _ in 0..100 {
                    if !ctx.execute_pending_job() {
                        break;
                    }
                }
                Self::ensure_budget(&deadline)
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
            for _ in 0..100 {
                if !ctx.execute_pending_job() {
                    break;
                }
            }
            Self::ensure_budget(&deadline).context("Initial timer microtask deadline")?;
            Self::drain_errors(&bridge, &mut warnings)
                .context("Initial event diagnostic drain failed")?;
            warnings.truncate(100);
            Ok(rquickjs::Persistent::save(&ctx, bridge))
        })?;
        Ok(Self {
            bridge,
            promise_rejections,
            context,
            _runtime: runtime,
            deadline,
            warnings,
            budget,
            large_script_budget,
            startup_tick_budget,
            ticks_run: 0,
            snapshot_limit: limits.mode.page_bytes_ceiling(),
            gc_threshold,
            background_heap_recovered: false,
            snapshot_cache: RefCell::new(None),
            graph,
            #[cfg(test)]
            serializations: Cell::new(0),
        })
    }
    fn drain_errors(bridge: &rquickjs::Object<'_>, warnings: &mut Vec<String>) -> Result<()> {
        let take: rquickjs::Function = bridge.get("takeErrors")?;
        let encoded: String = take.call(())?;
        let details: Vec<String> = serde_json::from_str(&encoded)?;
        for detail in details {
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
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        Ok((*self.shared_snapshot()?).clone())
    }

    /// The worker can retain the last good snapshot without copying it on each tick.
    pub fn shared_snapshot(&self) -> Result<Rc<Vec<u8>>> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.rearm_collection();
        let version = self.dom_version().ok();
        if let (Some(version), Some((cached, bytes))) = (version, &*self.snapshot_cache.borrow()) {
            if version == *cached {
                return Ok(bytes.clone());
            }
        }
        #[cfg(test)]
        self.serializations.set(self.serializations.get() + 1);
        let mut batch_size = 128;
        let rows = loop {
            let mut heap_pressure = false;
            match self.snapshot_rows(batch_size, &mut heap_pressure) {
                Err(_) if heap_pressure && batch_size > 1 => {
                    Self::ensure_budget(&self.deadline).context("DOM serialization timed out")?;
                    self._runtime.run_gc();
                    Self::ensure_budget(&self.deadline).context("DOM serialization timed out")?;
                    batch_size = if batch_size == 128 { 16 } else { 1 };
                }
                result => break result?,
            }
        };
        let dom = decode_snapshot(rows).context("DOM structure rejected")?;
        let mut output = String::new();
        to_html(&dom, &mut output, 0, &mut 0, self.snapshot_limit)
            .context("DOM to HTML conversion failed")?;
        if output.len() > self.snapshot_limit {
            bail!("Mutated HTML exceeds limit");
        }
        let bytes = Rc::new(output.into_bytes());
        // Serializing may itself run page code (getters), so cache only when the
        // version did not move while we were reading it.
        *self.snapshot_cache.borrow_mut() = match (version, self.dom_version().ok()) {
            (Some(before), Some(after)) if before == after => Some((after, bytes.clone())),
            _ => None,
        };
        Ok(bytes)
    }
    fn dom_version(&self) -> Result<f64> {
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let version: rquickjs::Function = bridge.get("domVersion")?;
            Ok(version.call::<_, f64>(())?)
        })
    }
    fn snapshot_rows(
        &self,
        batch_size: usize,
        heap_pressure: &mut bool,
    ) -> Result<Vec<SnapshotRow>> {
        self.context.with(|ctx| -> Result<_> {
            let bridge = self
                .bridge
                .clone()
                .restore(&ctx)
                .context("DOM bridge unavailable")?;
            let serialize: rquickjs::Function =
                bridge.get("serialize").context("DOM bridge unavailable")?;
            let mut rows = Vec::new();
            let mut bytes = 0;
            let mut restart = true;
            loop {
                let chunk: Option<String> = match serialize.call((restart, batch_size)) {
                    Ok(chunk) => chunk,
                    Err(error) => {
                        *heap_pressure = Self::is_heap_pressure(&ctx, &error);
                        Self::ensure_budget(&self.deadline)
                            .context("DOM serialization timed out")?;
                        if *heap_pressure {
                            return Err(error)
                                .context("DOM serialization exhausted JavaScript heap");
                        }
                        return Err(error).context("DOM serialization failed");
                    }
                };
                let Some(chunk) = chunk else { break };
                restart = false;
                bytes += chunk.len();
                if bytes > crate::engine::MAX_OUTPUT {
                    bail!("JavaScript DOM result too large");
                }
                let batch: Vec<SnapshotRow> =
                    serde_json::from_str(&chunk).context("Invalid serialized DOM")?;
                rows.extend(batch);
                if rows.len() > crate::engine::MAX_NODES {
                    bail!("Mutated DOM exceeds node limit");
                }
                Self::ensure_budget(&self.deadline).context("DOM serialization timed out")?;
            }
            Ok(rows)
        })
    }
    fn is_heap_pressure(ctx: &rquickjs::Ctx<'_>, error: &rquickjs::Error) -> bool {
        if !matches!(error, rquickjs::Error::Exception) {
            return false;
        }
        let exception = ctx.catch();
        // QuickJS returns null when it cannot allocate its error object.
        exception.is_null()
            || exception
                .as_exception()
                .and_then(|error| error.message())
                .is_some_and(|message| message == "out of memory")
    }
    pub fn take_script_http(&mut self) -> Result<Option<crate::protocol::ScriptHttpRequest>> {
        match self.take_page_script_http()? {
            Some(request) => Ok(Some(request)),
            // Module loads wait behind everything the page itself asked for.
            None => {
                self.graph.collect_imports();
                self.run_ready_waiting()?;
                self.graph.collect_imports();
                Ok(self.graph.next_request())
            }
        }
    }
    fn take_page_script_http(&self) -> Result<Option<crate::protocol::ScriptHttpRequest>> {
        self.reset_deadline();
        let mut heap_pressure = false;
        let submit = |heap_pressure: &mut bool| {
            self.context.with(|ctx| -> Result<_> {
                let bridge = self.bridge.clone().restore(&ctx)?;
                let take: rquickjs::Function = bridge.get("takeScriptHttp")?;
                let encoded: String = match take.call(()) {
                    Ok(encoded) => encoded,
                    Err(error) => {
                        *heap_pressure = Self::is_heap_pressure(&ctx, &error);
                        return Err(error.into());
                    }
                };
                let request: Option<crate::protocol::ScriptHttpRequest> =
                    serde_json::from_str(&encoded)?;
                if request.is_some() {
                    let acknowledge: rquickjs::Function = bridge.get("acknowledgeScriptHttp")?;
                    acknowledge.call::<_, ()>(())?;
                }
                Ok(request)
            })
        };
        let result = submit(&mut heap_pressure);
        if !heap_pressure || cpu_budget::overdue(&self.deadline) {
            return result;
        }
        self._runtime.run_gc();
        Self::ensure_budget(&self.deadline)?;
        // The bridge holds the selected request until the broker side accepts
        // its serialization, so retrying cannot silently skip that request.
        submit(&mut heap_pressure)
    }
    /// A module the broker delivered or refused: store it, then run every entry that was
    /// waiting for it, which may in turn miss the next import and wait again.
    fn complete_module(
        &mut self,
        address: String,
        result: &crate::protocol::ScriptHttpResult,
    ) -> Result<()> {
        // An empty module has a valid, empty namespace. HTTP failures use a non-2xx status.
        if (200..=299).contains(&result.status) {
            self.graph.hint(&address, &result.text);
            self.graph
                .shared
                .sources
                .borrow_mut()
                .insert(address, result.text.clone());
        } else {
            self.graph.shared.failed.borrow_mut().insert(address);
        }
        self.run_ready_waiting()
    }
    /// Declare again every waiting entry whose missing import has arrived or been refused.
    fn run_ready_waiting(&mut self) -> Result<()> {
        if !self.graph.runnable() {
            return Ok(());
        }
        // Declaring and running an application-sized module is the same work as its script chunk.
        cpu_budget::arm(&self.deadline, self.large_script_budget.max(self.budget));
        self.rearm_collection();
        let (ready, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.graph.waiting)
            .into_iter()
            .partition(|entry| self.graph.ready(&entry.needs));
        self.graph.waiting = rest;
        let deadline = self.deadline.clone();
        let shared = self.graph.shared.clone();
        for entry in ready {
            shared.missing.borrow_mut().clear();
            let graph = &mut self.graph;
            let warnings = &mut self.warnings;
            self.context.with(|ctx| -> Result<()> {
                let outcome = shared
                    .declare(&ctx, &entry.name, &entry.source)
                    .and_then(|module| module.eval())
                    .map(|_| ());
                if outcome.is_err() {
                    let error = ctx.catch();
                    if cpu_budget::overdue(&deadline) {
                        bail!("JavaScript execution deadline exceeded (module evaluation)");
                    }
                    let miss = shared.missing.borrow_mut().pop();
                    if let Some(needs) = miss {
                        graph.want(needs.clone());
                        graph.waiting.push(modules::Waiting { needs, ..entry });
                    } else {
                        let detail = error
                            .as_exception()
                            .and_then(|e| e.message())
                            .or_else(|| error.as_string().and_then(|value| value.to_string().ok()))
                            .unwrap_or_else(|| "threw a value without an error message".into());
                        let detail: String = crate::engine::safe_text(&detail)
                            .replace(['\n', '\t'], " ")
                            .chars()
                            .take(180)
                            .collect();
                        if warnings.len() < 100 {
                            warnings.push(format!("Script {}: {detail}", entry.label));
                        }
                    }
                }
                for _ in 0..100 {
                    if !ctx.execute_pending_job() {
                        break;
                    }
                }
                Ok(())
            })?;
            Self::ensure_budget(&self.deadline)?;
        }
        self.run_ready_imports()
    }
    /// Settle every `import()` whose module can now be linked, or never will be.
    fn run_ready_imports(&mut self) -> Result<()> {
        let (ready, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.graph.imports)
            .into_iter()
            .partition(|entry| self.graph.ready(&entry.needs));
        self.graph.imports = rest;
        let shared = self.graph.shared.clone();
        for mut entry in ready {
            shared.missing.borrow_mut().clear();
            let graph = &mut self.graph;
            self.context.with(|ctx| -> Result<()> {
                let bridge = self.bridge.clone().restore(&ctx)?;
                let settle: rquickjs::Function = bridge.get("settleImport")?;
                let known = shared.declared.borrow().contains(&entry.address);
                let linked = if known {
                    Ok(())
                } else {
                    shared.load(&ctx, &entry.address).map(|_| ())
                };
                let outcome =
                    linked.and_then(|()| rquickjs::Module::import(&ctx, entry.address.as_str()));
                Self::ensure_budget(&self.deadline).context("dynamic import")?;
                match outcome {
                    Ok(promise) => settle.call::<_, ()>((entry.id, promise))?,
                    Err(error) => {
                        let value = if matches!(error, rquickjs::Error::Exception) {
                            ctx.catch()
                        } else {
                            rquickjs::Value::new_undefined(ctx.clone())
                        };
                        let miss = shared.missing.borrow_mut().pop();
                        if let Some(needs) = miss {
                            graph.want(needs.clone());
                            entry.needs = needs;
                            graph.imports.push(entry);
                        } else {
                            let fail: rquickjs::Function = bridge.get("failImport")?;
                            fail.call::<_, ()>((entry.id, entry.address.as_str(), value))?;
                        }
                    }
                }
                for _ in 0..100 {
                    if !ctx.execute_pending_job() {
                        break;
                    }
                }
                Self::drain_errors(&bridge, &mut self.warnings)
            })?;
            Self::ensure_budget(&self.deadline)?;
        }
        Ok(())
    }
    pub fn complete_script_http(
        &mut self,
        result: &crate::protocol::ScriptHttpResult,
    ) -> Result<()> {
        // A deadline error alone does not say which script ran out of time.
        self.complete_script_http_inner(result).map_err(|error| {
            let message = format!("{error:#}");
            if message.contains("deadline exceeded") {
                anyhow::anyhow!(
                    "{message} ({} byte script, request {})",
                    result.text.len(),
                    result.id
                )
            } else {
                error
            }
        })
    }
    fn complete_script_http_inner(
        &mut self,
        result: &crate::protocol::ScriptHttpResult,
    ) -> Result<()> {
        result.validate()?;
        if let Some(address) = self.graph.finish(result.id) {
            return self.complete_module(address, result);
        }
        // XHR, fetch and media completions always run under the normal deadline.
        self.reset_deadline();
        self.rearm_collection();
        let mut heap_pressure = false;
        let completed = self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let start_script: rquickjs::Function = bridge.get("startDynamicScript")?;
            let call = if start_script.call::<_, bool>((result.id,))? {
                // Only dynamic scripts run load/error handlers capable of bootstrapping
                // an application. Use actual page ticks, not the shared HTTP id sequence.
                if result.text.len() > LARGE_SCRIPT_BYTES || self.ticks_run < STARTUP_TICKS {
                    cpu_budget::arm(&self.deadline, self.large_script_budget.max(self.budget));
                }
                let loaded = (200..=299).contains(&result.status);
                if loaded {
                    let mut options = rquickjs::context::EvalOptions::default();
                    options.strict = false;
                    options.filename = Some(format!("metis-dynamic-script-{}", result.id));
                    let evaluation =
                        ctx.eval_with_options::<(), _>(result.text.as_bytes().to_vec(), options);
                    if let Err(error) = evaluation {
                        if matches!(error, rquickjs::Error::Exception) {
                            let mut value = ctx.catch();
                            Self::ensure_budget(&self.deadline)?;
                            let emit: rquickjs::Function = bridge.get("emitScriptError")?;
                            let detail = if result.muted_script_errors {
                                value = rquickjs::Value::new_null(ctx.clone());
                                "Script error."
                            } else {
                                "Dynamic script raised an exception"
                            };
                            if !emit.call::<_, bool>((value, detail))? {
                                self.warnings.push(detail.into());
                            }
                        } else {
                            return Err(error.into());
                        }
                    }
                    for _ in 0..100 {
                        if !ctx.execute_pending_job() {
                            break;
                        }
                    }
                    Self::ensure_budget(&self.deadline)?;
                }
                let finish: rquickjs::Function = bridge.get("finishDynamicScript")?;
                finish.call::<_, ()>((if loaded { "load" } else { "error" },))
            } else {
                let complete: rquickjs::Function = bridge.get("completeScriptHttp")?;
                complete.call::<_, ()>((serde_json::to_string(result)?,))
            };
            if let Err(error) = &call {
                heap_pressure = Self::is_heap_pressure(&ctx, error);
            }
            Self::ensure_budget(&self.deadline)?;
            call?;
            for _ in 0..100 {
                if !ctx.execute_pending_job() {
                    break;
                }
            }
            Self::ensure_budget(&self.deadline)?;
            Self::drain_errors(&bridge, &mut self.warnings)
        });
        if completed.is_err() && heap_pressure && !self.background_heap_recovered {
            return self.recover_heap();
        }
        completed
    }
    pub fn take_navigation(&self) -> Result<Option<crate::protocol::NavigationRequest>> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let take: rquickjs::Function = bridge.get("takeNavigation")?;
            let encoded: String = take.call(())?;
            let request: Option<crate::protocol::NavigationRequest> =
                serde_json::from_str(&encoded)?;
            if let Some(request) = &request {
                request.validate()?;
            }
            Ok(request)
        })
    }
    pub fn commit_location(&mut self, parts: &crate::protocol::LocationParts) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        parts.validate()?;
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let commit: rquickjs::Function = bridge.get("commitLocation")?;
            commit.call::<_, ()>((serde_json::to_string(parts)?,))?;
            for _ in 0..100 {
                if !ctx.execute_pending_job() {
                    break;
                }
            }
            Self::ensure_budget(&self.deadline)?;
            Self::drain_errors(&bridge, &mut self.warnings)
        })
    }
    pub fn set_field(&mut self, field: &crate::protocol::FieldUpdate) -> Result<bool> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let set: rquickjs::Function = bridge.get("setField")?;
            Ok(set.call((field.target, field.value.as_str(), field.checked))?)
        })
    }
    pub fn event(&mut self, target: usize, kind: &str, value: Option<&str>) -> Result<bool> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.rearm_collection();
        self.context.with(|ctx| -> Result<bool> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let event: rquickjs::Function = bridge.get("event")?;
            let result = event.call((target, kind, value));
            if result.is_err() {
                ctx.catch();
            }
            Self::ensure_budget(&self.deadline)?;
            let prevented = result?;
            for _ in 0..100 {
                if !ctx.execute_pending_job() {
                    break;
                }
            }
            Self::ensure_budget(&self.deadline)?;
            Self::drain_errors(&bridge, &mut self.warnings)?;
            Ok(prevented)
        })
    }
    /// The node the document currently has focused, if any.
    pub fn focused(&self) -> Result<Option<usize>> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let focused: rquickjs::Function = bridge.get("focused")?;
            Ok(focused.call(())?)
        })
    }
    pub fn has_timers(&self) -> Result<bool> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        let jobs = self._runtime.is_job_pending() || !self.promise_rejections.borrow().is_empty();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let pending: rquickjs::Function = bridge.get("pending")?;
            Ok(jobs || self.graph.busy() || pending.call::<_, bool>(())?)
        })
    }
    pub fn set_viewport(&mut self, columns: usize) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline();
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let update: rquickjs::Function = bridge.get("viewport")?;
            let result = update.call::<_, bool>((columns.clamp(10, 240),));
            if result.is_err() {
                ctx.catch();
            }
            Self::ensure_budget(&self.deadline)?;
            if result? {
                for _ in 0..100 {
                    if !ctx.execute_pending_job() {
                        break;
                    }
                }
                Self::ensure_budget(&self.deadline)?;
                Self::drain_errors(&bridge, &mut self.warnings)?;
            }
            Ok(())
        })
    }
    fn drain_background_jobs(
        ctx: &rquickjs::Ctx<'_>,
        yield_at: Instant,
        remaining: &mut usize,
    ) -> bool {
        while *remaining > 0 && Instant::now() < yield_at {
            if !ctx.execute_pending_job() {
                return true;
            }
            *remaining -= 1;
        }
        false
    }
    fn run_background_callbacks(
        bridge: &rquickjs::Object<'_>,
        milliseconds: u32,
        yield_at: Instant,
        deadline: &Cell<Instant>,
        mut checkpoint: impl FnMut() -> Result<bool>,
    ) -> Result<()> {
        let check = |result: rquickjs::Result<()>, phase: &'static str| {
            if cpu_budget::overdue(deadline) {
                bail!("JavaScript execution deadline exceeded ({phase} callback deadline)");
            }
            result.context(phase)
        };
        let start: rquickjs::Function = bridge.get("startTimerTurn")?;
        let run: rquickjs::Function = bridge.get("runDueTimer")?;
        check(start.call::<_, ()>((milliseconds,)), "timer")?;
        for _ in 0..8 {
            if Instant::now() >= yield_at {
                break;
            }
            let ran = run.call::<_, bool>(());
            if cpu_budget::overdue(deadline) {
                bail!("JavaScript execution deadline exceeded (timer callback deadline)");
            }
            if !ran.context("timer")? {
                break;
            }
            if !checkpoint()? {
                return Ok(());
            }
        }
        if Instant::now() < yield_at {
            check(
                (|| {
                    let start: rquickjs::Function = bridge.get("startFrame")?;
                    let run: rquickjs::Function = bridge.get("runFrameCallback")?;
                    if start.call::<_, bool>(())? {
                        while Instant::now() < yield_at && run.call::<_, bool>(())? {}
                    }
                    Ok(())
                })(),
                "animation frame",
            )?;
        }
        for (name, phase) in [("runMessageTask", "message"), ("runHistoryTask", "history")] {
            if Instant::now() >= yield_at {
                break;
            }
            check(
                bridge
                    .get::<_, rquickjs::Function>(name)
                    .and_then(|task| task.call(())),
                phase,
            )?;
        }
        Ok(())
    }
    pub fn tick(&mut self, milliseconds: u32) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        let allowance = tick_allowance(self.ticks_run, self.startup_tick_budget, self.budget);
        self.ticks_run = self.ticks_run.saturating_add(1);
        if allowance > self.budget {
            cpu_budget::arm(&self.deadline, allowance);
        } else {
            self.reset_deadline();
        }
        let yield_at = self.deadline.get() - allowance / 2;
        self.rearm_collection();
        let resume_checkpoint = self._runtime.is_job_pending();
        let mut heap_pressure = false;
        let result = self.context.with(|ctx| -> Result<()> {
            let result = (|| -> Result<()> {
                let bridge = self
                    .bridge
                    .clone()
                    .restore(&ctx)
                    .context("runtime bridge")?;
                let mut remaining_jobs = 32;
                let mut checkpoint = || {
                    let drained = Self::drain_background_jobs(&ctx, yield_at, &mut remaining_jobs);
                    Self::ensure_budget(&self.deadline)
                        .context("JavaScript execution deadline exceeded (microtask deadline)")?;
                    Ok(drained)
                };
                if resume_checkpoint {
                    // A pending checkpoint belongs to the previous task. Advance
                    // the clock for jobs without starting another callback.
                    bridge
                        .get::<_, rquickjs::Function>("startTimerTurn")?
                        .call::<_, ()>((milliseconds,))?;
                } else {
                    Self::run_background_callbacks(
                        &bridge,
                        milliseconds,
                        yield_at,
                        &self.deadline,
                        &mut checkpoint,
                    )?;
                }
                // Do not start another job late in this tick. A job that does
                // start still runs under the original hard execution deadline.
                let jobs_drained = checkpoint()?;
                if jobs_drained
                    && Instant::now() < yield_at
                    && !self.promise_rejections.borrow().is_empty()
                {
                    let notify: rquickjs::Function = bridge
                        .get("promiseRejection")
                        .context("Promise rejection bridge")?;
                    // A handler may reject or handle a promise while being called.
                    // Remove one event before calling it and release the Rust borrow.
                    let count = self.promise_rejections.borrow().len();
                    for _ in 0..count {
                        if Instant::now() >= yield_at {
                            break;
                        }
                        let event = {
                            let mut pending = self.promise_rejections.borrow_mut();
                            (!pending.is_empty()).then(|| pending.remove(0))
                        };
                        let Some((promise, reason, handled)) = event else {
                            break;
                        };
                        notify
                            .call::<_, ()>((promise.restore(&ctx)?, reason.restore(&ctx)?, handled))
                            .context("Promise rejection dispatch")?;
                    }
                    Self::ensure_budget(&self.deadline)
                        .context("Promise rejection event deadline")?;
                }
                Self::drain_errors(&bridge, &mut self.warnings).context("diagnostic collection")?;
                Ok(())
            })();
            if let Err(error) = &result {
                match error.downcast_ref::<rquickjs::Error>() {
                    Some(error) => heap_pressure = Self::is_heap_pressure(&ctx, error),
                    None => {
                        ctx.catch();
                    }
                }
            }
            result
        });
        if result.is_ok() {
            self.background_heap_recovered = false;
        } else if heap_pressure && !self.background_heap_recovered {
            return self.recover_heap();
        }
        result
    }
    /// A callback may already have changed the DOM. Never re-run it during
    /// recovery; the next tick can continue pending work.
    fn recover_heap(&mut self) -> Result<()> {
        self.background_heap_recovered = true;
        self._runtime.run_gc();
        Self::ensure_budget(&self.deadline).context("Background heap recovery deadline")?;
        let warning = "JavaScript background heap pressure; deferred remaining tasks";
        if self.warnings.len() < 100 && !self.warnings.iter().any(|entry| entry == warning) {
            self.warnings.push(warning.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod character_data_tests;
#[cfg(test)]
mod custom_element_tests;
#[cfg(test)]
mod document_tests;
#[cfg(test)]
mod event_tests;
#[cfg(test)]
mod html_element_tests;
#[cfg(test)]
mod html_fragment_tests;
#[cfg(test)]
mod idle_tests;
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
            check(typeof __metisEnvironment==='undefined' && typeof navigator.clipboard==='undefined','no leaked state or fake capabilities');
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
            execute(b"<p>readable</p><script>new WebSocket('wss://fixture.invalid/')</script>")
                .unwrap();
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
    fn execute_with_broker(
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
            ("import 'data:text/javascript,export default 1';", None),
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
    fn module_scripts_defer_to_a_nomodule_fallback() {
        let html = br#"
            <script type="module">document.getElementById('result').textContent+='module ';</script>
            <script nomodule>document.getElementById('result').textContent+='fallback ';</script>
            <p id="result"></p>
            <script>document.addEventListener('DOMContentLoaded',()=>{});</script>
        "#;
        let (html, _) = execute_resources(html, &BTreeMap::new()).unwrap();
        let html = String::from_utf8(html).unwrap();
        assert!(!html.contains("module "), "{html}");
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
        let html=b"<p id='result'>initial</p><script>document.getElementById('result').textContent='bad';</script><script nonce='trusted'>try{(function(){}).constructor(\"document.title='escaped'\")();}catch(e){document.getElementById('result').textContent='nonce allowed and eval blocked';}</script>";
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
