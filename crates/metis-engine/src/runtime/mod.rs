use anyhow::{bail, Context as _, Result};
use ego_tree::NodeRef;
use scraper::{Html, Node, Selector};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Default, Serialize, Deserialize)]
struct DomNode {
    tag: String,
    #[serde(default)]
    node_id: usize,
    #[serde(default)]
    text: String,
    #[serde(default)]
    attrs: BTreeMap<String, String>,
    #[serde(default)]
    children: Vec<DomNode>,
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
            result.attrs = el
                .attrs()
                .filter(|(k, _)| *k != "data-metis-node-id")
                .map(|(k, v)| (k.into(), v.into()))
                .collect();
        }
        _ => result.tag = "#document".into(),
    }
    for child in node.children() {
        result.children.push(from_node(child, depth + 1, count)?);
    }
    Ok(result)
}
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn to_html(node: &DomNode, out: &mut String, depth: usize, count: &mut usize) -> Result<()> {
    *count += 1;
    if depth > 256 || *count > crate::engine::MAX_NODES || out.len() > crate::engine::MAX_INPUT {
        bail!("Mutated DOM exceeds limits");
    }
    if node.tag == "script" {
        return Ok(());
    }
    if node.tag == "#text" {
        out.push_str(&escape(&node.text));
        return Ok(());
    }
    let is_element = !node.tag.starts_with('#');
    if is_element {
        if node.tag.is_empty()
            || !node
                .tag
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            bail!("Invalid DOM tag");
        }
        out.push('<');
        out.push_str(&node.tag);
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
    for child in &node.children {
        to_html(child, out, depth + 1, count)?;
    }
    if is_element
        && !matches!(
            node.tag.as_str(),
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
        out.push_str(&node.tag);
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
        let document = Html::parse_document(&String::from_utf8_lossy(html));
        let values = crate::csp::combined(&document, headers)?;
        let policy = crate::csp::Policy::new(base, &values);
        let mut scripts = Vec::new();
        let mut warnings = Vec::new();
        for script in document.select(&Selector::parse("script").expect("static selector")) {
            let kind = script.value().attr("type").unwrap_or("");
            if matches!(kind, "" | "text/javascript" | "application/javascript") {
                if let Some(src) = script.value().attr("src") {
                    let allowed = url::Url::parse(base)
                        .and_then(|u| u.join(src))
                        .is_ok_and(|u| {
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
        Self::build(document, scripts, warnings, policy, limits)
    }

    fn build(
        document: Html,
        scripts: Vec<String>,
        mut warnings: Vec<String>,
        policy: crate::csp::Policy,
        limits: &crate::limits::Limits,
    ) -> Result<Self> {
        let mut dom = from_node(document.tree.root(), 0, &mut 0)?;
        fn strip_handlers(node: &mut DomNode, policy: &crate::csp::Policy) {
            node.attrs.retain(|key, value| {
                !key.starts_with("on") || policy.inline(value, true, true, None)
            });
            for child in &mut node.children {
                strip_handlers(child, policy);
            }
        }
        strip_handlers(&mut dom, &policy);
        let runtime = rquickjs::Runtime::new()?;
        runtime.set_memory_limit(limits.javascript_memory_mb * 1024 * 1024);
        runtime.set_max_stack_size(256 * 1024);
        let deadline = std::sync::Arc::new(std::sync::Mutex::new(Instant::now()));
        let interrupt = deadline.clone();
        let budget = Duration::from_millis(limits.javascript_timeout_ms);
        runtime.set_interrupt_handler(Some(Box::new(move || {
            interrupt
                .lock()
                .map(|start| start.elapsed() > budget)
                .unwrap_or(true)
        })));
        let context = rquickjs::Context::full(&runtime)?;
        let bridge = context.with(|ctx| -> Result<_> {
            ctx.globals()
                .set("__metisInput", serde_json::to_string(&dom)?)?;
            let bridge: rquickjs::Object = ctx
                .eval(include_str!("dom.js"))
                .context("DOM bootstrap failed")?;
            if !policy.eval() {
                ctx.eval::<(), _>(include_str!("lockdown.js"))?;
            }
            for (index, script) in scripts.iter().take(100).enumerate() {
                if ctx.eval::<(), _>(script.as_bytes()).is_err() {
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
                    bail!("JavaScript execution deadline exceeded");
                }
            }
            let ready: rquickjs::Function = bridge.get("ready")?;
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
            if tick.call::<_, usize>((0u32,)).is_err() {
                ctx.catch();
                warnings.push("Timer callback failed".into());
            }
            warnings.truncate(100);
            Ok(rquickjs::Persistent::save(&ctx, bridge))
        })?;
        Ok(Self {
            bridge,
            context,
            _runtime: runtime,
            deadline,
            warnings,
        })
    }
    fn reset_deadline(&self) -> Result<()> {
        *self
            .deadline
            .lock()
            .map_err(|_| anyhow::anyhow!("VM deadline lock"))? = Instant::now();
        Ok(())
    }
    pub fn snapshot(&self) -> Result<Vec<u8>> {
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
        let mut output = String::new();
        to_html(&dom, &mut output, 0, &mut 0)?;
        if output.len() > crate::engine::MAX_INPUT {
            bail!("Mutated HTML exceeds limit");
        }
        Ok(output.into_bytes())
    }
    pub fn set_field(&mut self, field: &crate::protocol::FieldUpdate) -> Result<bool> {
        self.reset_deadline()?;
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let set: rquickjs::Function = bridge.get("setField")?;
            Ok(set.call((field.target, field.value.as_str(), field.checked))?)
        })
    }
    pub fn event(&mut self, target: usize, kind: &str, value: Option<&str>) -> Result<bool> {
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
            Ok(prevented)
        })
    }
    pub fn has_timers(&self) -> Result<bool> {
        self.reset_deadline()?;
        let jobs = self._runtime.is_job_pending();
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let pending: rquickjs::Function = bridge.get("pending")?;
            Ok(jobs || pending.call::<_, bool>(())?)
        })
    }
    pub fn tick(&mut self, milliseconds: u32) -> Result<()> {
        self.reset_deadline()?;
        self.context.with(|ctx| -> Result<()> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let tick: rquickjs::Function = bridge.get("tick")?;
            tick.call::<_, usize>((milliseconds,))?;
            for _ in 0..100 {
                if !ctx.execute_pending_job() {
                    break;
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn infinite_loop_is_interrupted() {
        let start = Instant::now();
        assert!(execute(b"<script>while(true){}</script>").is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
