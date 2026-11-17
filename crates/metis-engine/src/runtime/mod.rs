use anyhow::{bail, Context as _, Result};
use ego_tree::NodeRef;
use scraper::{Html, Node, Selector};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

mod fragment_parser;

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
    #[serde(default)]
    text: String,
    #[serde(default)]
    attrs: BTreeMap<String, String>,
    #[serde(default)]
    children: Vec<DomNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    template_content: Option<Box<DomNode>>,
}
fn from_node(node: NodeRef<'_, Node>, depth: usize, count: &mut usize) -> Result<DomNode> {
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
            result.namespace = Some(el.name.ns.to_string());
            result.prefix = el.name.prefix.as_ref().map(ToString::to_string);
            result.attrs = el
                .attrs()
                .filter(|(k, _)| *k != "data-metis-node-id")
                .map(|(k, v)| (k.into(), v.into()))
                .collect();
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
        let converted = from_node(child, depth + 1, count)?;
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
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
// Unprefixed STYLE can reparse as HTML RAWTEXT or as foreign text, depending
// on its output ancestry. Collect text before escaping markup delimiters,
// including delimiters split across text nodes.
fn style_text(node: &DomNode, out: &mut String, depth: usize, count: &mut usize) -> Result<()> {
    *count += 1;
    if depth > 256 || *count > crate::engine::MAX_NODES {
        bail!("Mutated style exceeds limits");
    }
    if matches!(node.tag.as_str(), "#text" | "#cdata-section") {
        if out.len().saturating_add(node.text.len()) > crate::engine::MAX_INPUT {
            bail!("Mutated style exceeds limits");
        }
        out.push_str(&node.text);
    } else if node.tag != "#comment" {
        for child in &node.children {
            style_text(child, out, depth + 1, count)?;
        }
    }
    Ok(())
}
fn validate_snapshot_tree(node: &DomNode, depth: usize, count: &mut usize) -> Result<()> {
    *count += 1;
    if depth > 256 || *count > crate::engine::MAX_NODES {
        bail!("Mutated DOM exceeds limits");
    }
    for child in &node.children {
        validate_snapshot_tree(child, depth + 1, count)?;
    }
    if let Some(content) = &node.template_content {
        validate_snapshot_tree(content, depth + 1, count)?;
    }
    Ok(())
}
fn to_html(node: &DomNode, out: &mut String, depth: usize, count: &mut usize) -> Result<()> {
    *count += 1;
    if depth > 256 || *count > crate::engine::MAX_NODES || out.len() > crate::engine::MAX_INPUT {
        bail!("Mutated DOM exceeds limits");
    }
    if node.tag == "script" {
        return Ok(());
    }
    if matches!(node.tag.as_str(), "#text" | "#cdata-section") {
        out.push_str(&escape(&node.text));
        return Ok(());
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
        for (key, value) in &node.attrs {
            if key == "data-metis-node-id" {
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
            out.push_str(&escape(value));
            out.push('"');
        }
        out.push('>');
    }
    if qualified_name.eq_ignore_ascii_case("style") {
        let mut text = String::new();
        for child in &node.children {
            style_text(child, &mut text, depth + 1, count)?;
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
            if out.len() > crate::engine::MAX_INPUT {
                bail!("Mutated style exceeds limits");
            }
        }
    } else {
        for child in &node.children {
            to_html(child, out, depth + 1, count)?;
        }
        // Associated template_content stays in the VM, not in layout HTML:
        // re-parsing it below a foreign/prefixed template could activate inert
        // styles, metadata or references. The complete JSON tree is validated
        // before this projection, including every omitted content subtree.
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

/// Owns the VM and bridge across events. Persistent values drop before context/runtime.
pub struct Session {
    bridge: rquickjs::Persistent<rquickjs::Object<'static>>,
    context: rquickjs::Context,
    _runtime: rquickjs::Runtime,
    deadline: std::sync::Arc<std::sync::Mutex<Instant>>,
    pub warnings: Vec<String>,
    budget: Duration,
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
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        let document = Html::parse_document(&String::from_utf8_lossy(html));
        let values = crate::csp::combined(&document, headers)?;
        let policy = crate::csp::Policy::new(base, &values);
        let document_url = url::Url::parse(base)?;
        let resource_base = document
            .select(&Selector::parse("base[href]").expect("static selector"))
            .find(|node| crate::html_tree::active(*node))
            .and_then(|node| node.value().attr("href"))
            .and_then(|href| document_url.join(href).ok())
            .filter(|url| policy.base(url))
            .unwrap_or(document_url);
        let mut scripts = Vec::new();
        let mut warnings = Vec::new();
        for script in document
            .select(&Selector::parse("script").expect("static selector"))
            .filter(|node| crate::html_tree::active(*node))
        {
            let kind = script.value().attr("type").unwrap_or("");
            if matches!(kind, "" | "text/javascript" | "application/javascript") {
                if let Some(src) = script.value().attr("src") {
                    let allowed = resource_base.join(src).is_ok_and(|u| {
                        policy.resource_integrity(
                            &u,
                            true,
                            script.value().attr("nonce"),
                            script.value().attr("integrity"),
                        )
                    });
                    if let Some(source) = resources.get(src).filter(|body| {
                        allowed
                            && script
                                .value()
                                .attr("integrity")
                                .is_none_or(|s| crate::csp::integrity_matches(s, body))
                    }) {
                        scripts.push(source.clone());
                    } else {
                        warnings.push("External script unavailable or blocked".into());
                    }
                } else {
                    let source = script.text().collect::<String>();
                    if policy.inline(&source, true, false, script.value().attr("nonce")) {
                        scripts.push(source);
                    } else {
                        warnings.push("Inline script blocked by CSP".into());
                    }
                }
            } else if kind == "module" {
                warnings.push("JavaScript modules are unsupported".into());
            }
        }
        Self::build(document, scripts, warnings, policy, limits, base, columns)
    }

    fn build(
        document: Html,
        scripts: Vec<String>,
        mut warnings: Vec<String>,
        policy: crate::csp::Policy,
        limits: &crate::limits::Limits,
        document_url: &str,
        columns: usize,
    ) -> Result<Self> {
        let mut dom =
            from_node(document.tree.root(), 0, &mut 0).context("DOM input construction failed")?;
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
        let runtime = rquickjs::Runtime::new().context("JavaScript runtime allocation failed")?;
        runtime.set_memory_limit(limits.javascript_memory_mb * 1024 * 1024);
        runtime.set_max_stack_size(limits.mode.javascript_stack_bytes());
        let deadline = std::sync::Arc::new(std::sync::Mutex::new(Instant::now()));
        let interrupt = deadline.clone();
        let budget = Duration::from_millis(limits.javascript_timeout_ms);
        runtime.set_interrupt_handler(Some(Box::new(move || {
            interrupt
                .lock()
                .map(|start| start.elapsed() > budget)
                .unwrap_or(true)
        })));
        let context =
            rquickjs::Context::full(&runtime).context("JavaScript context allocation failed")?;
        let bridge = context.with(|ctx| -> Result<_> {
            let parser_bootstrap = fragment_parser::install(ctx.clone());
            if parser_bootstrap.is_err() {
                ctx.catch();
            }
            Self::ensure_budget(&deadline, budget)
                .context("HTML fragment parser bootstrap failed")?;
            parser_bootstrap.context("HTML fragment parser bootstrap failed")?;
            let fragments: rquickjs::Function = ctx.eval(include_str!("html_fragments.js"))?;
            ctx.globals().set("__metisHTMLFragmentFactory", fragments)?;
            let media: rquickjs::Function = ctx.eval(include_str!("media_queries.js"))?;
            ctx.globals().set("__metisMediaFactory", media)?;
            ctx.globals()
                .set("__metisViewportColumns", columns.clamp(10, 240))?;
            let scheduling: rquickjs::Function = ctx.eval(include_str!("scheduling.js"))?;
            ctx.globals().set("__metisSchedulingFactory", scheduling)?;
            let locations: rquickjs::Function = ctx.eval(include_str!("location.js"))?;
            ctx.globals().set("__metisLocationFactory", locations)?;
            ctx.globals().set(
                "__metisLocationParts",
                serde_json::to_string(&crate::protocol::LocationParts::new(document_url)?)?,
            )?;
            let selectors: rquickjs::Function = ctx
                .eval(include_str!("selectors.js"))
                .context("Selector bootstrap failed")?;
            ctx.globals().set("__metisSelectorFactory", selectors)?;
            let events: rquickjs::Function = ctx.eval(include_str!("events.js"))?;
            ctx.globals().set("__metisEventFactory", events)?;
            let mutations: rquickjs::Function = ctx.eval(include_str!("mutations.js"))?;
            ctx.globals().set("__metisMutationFactory", mutations)?;
            let clone: rquickjs::Function = ctx.eval(include_str!("message_clone.js"))?;
            ctx.globals().set("__metisMessageCloneFactory", clone)?;
            let messaging: rquickjs::Function = ctx.eval(include_str!("messaging.js"))?;
            ctx.globals().set("__metisMessagingFactory", messaging)?;
            let traversal: rquickjs::Function = ctx.eval(include_str!("traversal.js"))?;
            ctx.globals().set("__metisTraversalFactory", traversal)?;
            let character_data: rquickjs::Function = ctx.eval(include_str!("character_data.js"))?;
            ctx.globals()
                .set("__metisCharacterDataFactory", character_data)?;
            let styles: rquickjs::Function = ctx.eval(include_str!("style.js"))?;
            ctx.globals().set("__metisStyleFactory", styles)?;
            ctx.globals()
                .set("__metisInput", serde_json::to_string(&dom)?)?;
            ctx.globals().set(
                "__metisEnvironment",
                serde_json::to_string(&crate::environment::navigator())?,
            )?;
            let bridge: rquickjs::Object = ctx
                .eval(include_str!("dom.js"))
                .context("DOM bootstrap failed")?;
            if !policy.eval() {
                ctx.eval::<(), _>(include_str!("lockdown.js"))
                    .context("CSP lockdown failed")?;
            }
            for (index, script) in scripts.iter().take(100).enumerate() {
                // QuickJS's Rust wrapper defaults to strict mode. HTML classic
                // scripts instead opt in through their own "use strict" directive.
                let mut options = rquickjs::context::EvalOptions::default();
                options.strict = false;
                if ctx
                    .eval_with_options::<(), _>(script.as_bytes(), options)
                    .is_err()
                {
                    let error = ctx.catch();
                    let detail = error
                        .as_exception()
                        .and_then(|e| e.message())
                        .unwrap_or_else(|| "execution failed".into());
                    let detail: String = crate::engine::safe_text(&detail)
                        .replace(['\n', '\t'], " ")
                        .chars()
                        .take(180)
                        .collect();
                    warnings.push(format!("Script {}: {detail}", index + 1));
                }
                if deadline
                    .lock()
                    .map_err(|_| anyhow::anyhow!("VM deadline lock"))?
                    .elapsed()
                    > budget
                {
                    bail!(
                        "JavaScript execution deadline exceeded (script {} evaluation)",
                        index + 1
                    );
                }
                // A completed classic script is a microtask checkpoint. Drain
                // bounded native promise/observer jobs before the next script
                // or DOMContentLoaded, within the same document CPU budget.
                for _ in 0..100 {
                    if !ctx.execute_pending_job() {
                        break;
                    }
                }
                if deadline
                    .lock()
                    .map_err(|_| anyhow::anyhow!("VM deadline lock"))?
                    .elapsed()
                    > budget
                {
                    bail!(
                        "JavaScript execution deadline exceeded (script {} microtasks)",
                        index + 1
                    );
                }
            }
            let ready: rquickjs::Function = bridge
                .get("ready")
                .context("Initialization bridge unavailable")?;
            if ready.call::<_, ()>(()).is_err() {
                ctx.catch();
                warnings.push("Page initialization event failed".into());
            }
            for _ in 0..100 {
                if !ctx.execute_pending_job() {
                    break;
                }
            }
            let tick: rquickjs::Function = bridge.get("tick")?;
            if tick.call::<_, usize>((0u32, false)).is_err() {
                ctx.catch();
                warnings.push("Timer callback failed".into());
            }
            // Initial zero-delay timers may queue promise/observer jobs, but
            // port messages are separate tasks driven by subsequent ticks.
            for _ in 0..100 {
                if !ctx.execute_pending_job() {
                    break;
                }
            }
            Self::ensure_budget(&deadline, budget)?;
            Self::drain_errors(&bridge, &mut warnings)
                .context("Initial event diagnostic drain failed")?;
            warnings.truncate(100);
            Ok(rquickjs::Persistent::save(&ctx, bridge))
        })?;
        Ok(Self {
            bridge,
            context,
            _runtime: runtime,
            deadline,
            warnings,
            budget,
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
    fn ensure_budget(deadline: &std::sync::Mutex<Instant>, budget: Duration) -> Result<()> {
        if deadline
            .lock()
            .map_err(|_| anyhow::anyhow!("VM deadline lock"))?
            .elapsed()
            > budget
        {
            bail!("JavaScript execution deadline exceeded");
        }
        Ok(())
    }
    fn reset_deadline(&self) -> Result<()> {
        *self
            .deadline
            .lock()
            .map_err(|_| anyhow::anyhow!("VM deadline lock"))? = Instant::now();
        Ok(())
    }
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline()?;
        let result: String = self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let serialize: rquickjs::Function = bridge.get("serialize")?;
            Ok(serialize.call(())?)
        })?;
        if result.len() > crate::engine::MAX_OUTPUT {
            bail!("JavaScript DOM result too large");
        }
        let dom: DomNode = serde_json::from_str(&result)?;
        validate_snapshot_tree(&dom, 0, &mut 0)?;
        let mut output = String::new();
        to_html(&dom, &mut output, 0, &mut 0)?;
        if output.len() > crate::engine::MAX_INPUT {
            bail!("Mutated HTML exceeds limit");
        }
        Ok(output.into_bytes())
    }
    pub fn take_navigation(&self) -> Result<Option<crate::protocol::NavigationRequest>> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline()?;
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
        self.reset_deadline()?;
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let commit: rquickjs::Function = bridge.get("commitLocation")?;
            commit.call::<_, ()>((serde_json::to_string(parts)?,))?;
            for _ in 0..100 {
                if !ctx.execute_pending_job() {
                    break;
                }
            }
            Self::ensure_budget(&self.deadline, self.budget)?;
            Self::drain_errors(&bridge, &mut self.warnings)
        })
    }
    pub fn set_field(&mut self, field: &crate::protocol::FieldUpdate) -> Result<bool> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline()?;
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let set: rquickjs::Function = bridge.get("setField")?;
            Ok(set.call((field.target, field.value.as_str(), field.checked))?)
        })
    }
    pub fn event(&mut self, target: usize, kind: &str, value: Option<&str>) -> Result<bool> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline()?;
        self.context.with(|ctx| -> Result<bool> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let event: rquickjs::Function = bridge.get("event")?;
            let prevented = event.call((target, kind, value))?;
            for _ in 0..100 {
                if !ctx.execute_pending_job() {
                    break;
                }
            }
            Self::ensure_budget(&self.deadline, self.budget)?;
            Self::drain_errors(&bridge, &mut self.warnings)?;
            Ok(prevented)
        })
    }
    pub fn has_timers(&self) -> Result<bool> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline()?;
        let jobs = self._runtime.is_job_pending();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let pending: rquickjs::Function = bridge.get("pending")?;
            Ok(jobs || pending.call::<_, bool>(())?)
        })
    }
    pub fn set_viewport(&mut self, columns: usize) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline()?;
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let update: rquickjs::Function = bridge.get("viewport")?;
            let result = update.call::<_, bool>((columns.clamp(10, 240),));
            if result.is_err() {
                ctx.catch();
            }
            Self::ensure_budget(&self.deadline, self.budget)?;
            if result? {
                for _ in 0..100 {
                    if !ctx.execute_pending_job() {
                        break;
                    }
                }
                Self::ensure_budget(&self.deadline, self.budget)?;
                Self::drain_errors(&bridge, &mut self.warnings)?;
            }
            Ok(())
        })
    }
    pub fn tick(&mut self, milliseconds: u32) -> Result<()> {
        #[cfg(test)]
        let _test_vm = isolate_test_vm();
        self.reset_deadline()?;
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let tick: rquickjs::Function = bridge.get("tick")?;
            let result = tick.call::<_, usize>((milliseconds,));
            if result.is_err() {
                // Clear the pending VM exception before inspecting the clock;
                // an interrupt during dispatch cleanup is still a deadline
                // failure, rather than an unexplained QuickJS exception.
                ctx.catch();
            }
            Self::ensure_budget(&self.deadline, self.budget)?;
            result?;
            for _ in 0..100 {
                if !ctx.execute_pending_job() {
                    break;
                }
            }
            Self::ensure_budget(&self.deadline, self.budget)?;
            Self::drain_errors(&bridge, &mut self.warnings)?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod character_data_tests;
#[cfg(test)]
mod document_tests;
#[cfg(test)]
mod event_tests;
#[cfg(test)]
mod html_fragment_tests;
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
            check(typeof __metisEnvironment==='undefined' && typeof navigator.sendBeacon==='undefined' && typeof navigator.clipboard==='undefined','no leaked state or fake capabilities');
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
    fn unsupported_api_preserves_initial_page() {
        let (html, warnings) =
            execute(b"<p>readable</p><script>fetch('/secret')</script>").unwrap();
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
