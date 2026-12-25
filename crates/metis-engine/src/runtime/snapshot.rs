use super::*;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct DomNode {
    pub(super) tag: String,
    #[serde(default)]
    pub(super) namespace: Option<String>,
    #[serde(default)]
    pub(super) prefix: Option<String>,
    #[serde(default)]
    pub(super) node_id: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) shadow_scope: Option<usize>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) clickable: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) awaited: bool,
    #[serde(default)]
    pub(super) text: String,
    #[serde(default)]
    pub(super) attrs: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) attribute_namespaces: BTreeMap<String, (String, String)>,
    #[serde(default)]
    pub(super) children: Vec<DomNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) template_content: Option<Box<DomNode>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) computed_rules: Vec<computed_style::StyleRule>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) admitted_inline_style: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) initial_script: Option<usize>,
}
pub(super) fn from_node(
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
pub(super) fn push_bounded(out: &mut String, text: &str, limit: usize) -> Result<()> {
    if text.len() > limit.saturating_sub(out.len()) {
        bail!("Mutated HTML exceeds limits");
    }
    out.push_str(text);
    Ok(())
}
pub(super) fn push_escaped(out: &mut String, text: &str, limit: usize) -> Result<()> {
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
pub(super) fn style_text(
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
pub(super) struct SnapshotRow {
    pub(super) node: DomNode,
    pub(super) child_count: usize,
}

pub(super) fn decode_snapshot(rows: Vec<SnapshotRow>) -> Result<DomNode> {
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

pub(super) fn to_html(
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
        if node.awaited {
            out.push_str(" data-metis-load");
        }
        for (key, value) in &node.attrs {
            if key == "data-metis-node-id"
                || key == "data-metis-click"
                || key == "data-metis-load"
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
/// Shadow trees of one component hold the same `<style>` text; later ones name the first.
fn share_styles(dom: &mut DomNode) {
    use std::collections::{hash_map::Entry, HashMap};
    const SMALL: usize = 256;
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut open = vec![dom];
    while let Some(node) = open.pop() {
        if node.tag == "style" && node.shadow_scope.is_some() && node.node_id > 0 {
            let text: String = node.children.iter().map(|c| c.text.as_str()).collect();
            if text.len() < SMALL {
                continue;
            }
            match seen.entry(text) {
                Entry::Vacant(first) => {
                    first.insert(node.node_id);
                }
                Entry::Occupied(first) => {
                    node.children.clear();
                    node.attrs
                        .insert("data-metis-same".into(), first.get().to_string());
                }
            }
            continue;
        }
        open.extend(node.children.iter_mut().rev());
    }
}

impl Session {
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
                    self.heap_failure.set(true);
                    Self::ensure_budget(&self.deadline).context("DOM serialization timed out")?;
                    self._runtime.run_gc();
                    Self::ensure_budget(&self.deadline).context("DOM serialization timed out")?;
                    batch_size = if batch_size == 128 { 16 } else { 1 };
                }
                result => break result?,
            }
        };
        let mut dom = decode_snapshot(rows).context("DOM structure rejected")?;
        share_styles(&mut dom);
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
    pub(super) fn dom_version(&self) -> Result<f64> {
        self.context.with(|ctx| -> Result<_> {
            let bridge = self.bridge.clone().restore(&ctx)?;
            let version: rquickjs::Function = bridge.get("domVersion")?;
            Ok(version.call::<_, f64>(())?)
        })
    }
    pub(super) fn snapshot_rows(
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
}
