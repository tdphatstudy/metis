//! Reuse work between snapshots from the same VM. The byte comparison is
//! conservative: any ambiguity leaves the normal HTML parser in charge.
use super::{Layout, ParsedDocument, Result, TextRun, TextStyle};
use ego_tree::NodeId;
use scraper::{ElementRef, Html, Node};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Default)]
pub(super) struct TextCache {
    entries: HashMap<NodeId, Wrapped>,
    blocks: HashMap<NodeId, Block>,
    #[cfg(test)]
    block_hits: usize,
    bytes: usize,
    #[cfg(test)]
    hits: usize,
}

struct Wrapped {
    width: usize,
    left: usize,
    leading_space: bool,
    lines: Vec<String>,
    tail: String,
    cells: usize,
    space: bool,
    glyphs: usize,
}

impl Wrapped {
    fn bytes(&self) -> usize {
        self.tail.len()
            + self.lines.iter().map(String::len).sum::<usize>()
            + self.lines.len() * std::mem::size_of::<String>()
    }
}

impl ParsedDocument {
    /// Only a VM snapshot emits the canonical element identifiers below.
    pub fn parse_snapshot(html: &[u8], mode: crate::limits::ResourceMode) -> Result<Self> {
        let mut parsed = Self::build(html, mode, |text| {
            super::snapshot_tree::read(text).unwrap_or_else(|| Html::parse_document(text))
        })?;
        parsed.live = true;
        parsed.has_scopes = std::str::from_utf8(html)?.contains(" data-metis-scope=\"");
        if parsed.cacheable() {
            parsed.text_cache = Some(Rc::new(RefCell::new(TextCache::default())));
        }
        Ok(parsed)
    }

    /// Called only with the last successfully rendered snapshot and its
    /// successor. Markup, entities and parser-sensitive contexts fall back.
    pub fn update_snapshot(&mut self, old: &[u8], new: &[u8]) -> bool {
        let Some(cache) = &self.text_cache else {
            return false;
        };
        if new.len() > 512 * 1024 || old.len() != self.bytes {
            return false;
        }
        let Some(edits) = self.text_edits(old, new) else {
            return false;
        };
        // Validate every edit before changing the tree or invalidating entries.
        let mut cache = cache.borrow_mut();
        for (id, value) in edits {
            let child = self.document.tree.get(id).expect("validated text node");
            for parent in child.ancestors() {
                if let Some(block) = cache.blocks.remove(&parent.id()) {
                    cache.bytes -= block.bytes;
                }
            }
            if let Some(old) = cache.entries.remove(&id) {
                cache.bytes -= old.bytes();
            }
            let mut node = self.document.tree.get_mut(id).expect("validated text node");
            if let Node::Text(text) = node.value() {
                text.text = value.into();
            }
        }
        self.bytes = new.len();
        true
    }

    fn text_edits<'a>(&self, mut old: &[u8], mut new: &'a [u8]) -> Option<Vec<(NodeId, &'a str)>> {
        let mut edits = Vec::new();
        let mut elements = None;
        while old != new {
            if edits.len() >= 32 {
                return None;
            }
            let (tag, id, before, after, end, next_end) = Self::next_text(old, new)?;
            let element = if edits.is_empty() {
                self.document
                    .tree
                    .nodes()
                    .filter_map(ElementRef::wrap)
                    .find(|el| el.value().attr("data-metis-node-id") == Some(id))?
            } else {
                // Avoid scanning the whole DOM per changed leaf on a batch.
                let index = elements.get_or_insert_with(|| {
                    let mut index = HashMap::new();
                    for el in self.document.tree.nodes().filter_map(ElementRef::wrap) {
                        if let Some(key) = el.value().attr("data-metis-node-id") {
                            index.entry(key).or_insert(el);
                        }
                    }
                    index
                });
                *index.get(id)?
            };
            let child = Self::checked_child(element, tag, before)?;
            if edits.iter().any(|(pending, _)| *pending == child) {
                return None;
            }
            edits.push((child, after));
            old = &old[end..];
            new = &new[next_end..];
        }
        (!edits.is_empty()).then_some(edits)
    }

    fn next_text<'a, 'b>(
        old: &'a [u8],
        new: &'b [u8],
    ) -> Option<(&'a str, &'a str, &'a str, &'b str, usize, usize)> {
        let block = old
            .chunks(64)
            .zip(new.chunks(64))
            .position(|(a, b)| a != b)?
            * 64;
        let diff = block
            + old[block..]
                .iter()
                .zip(&new[block..])
                .position(|(a, b)| a != b)?;
        let start = old[..diff].iter().rposition(|b| *b == b'>')? + 1;
        let end = diff + old[diff..].iter().position(|b| *b == b'<')?;
        let next_end = diff + new[diff..].iter().position(|b| *b == b'<')?;
        let before = std::str::from_utf8(&old[start..end]).ok()?;
        let after = std::str::from_utf8(new.get(start..next_end)?).ok()?;
        for value in [before, after] {
            if value.trim().is_empty() || value.contains(['&', '<', '>', '\r', '\0']) {
                return None;
            }
        }
        let open = old[..start].iter().rposition(|b| *b == b'<')?;
        let header = std::str::from_utf8(&old[open + 1..start - 1]).ok()?;
        let (tag, attrs) = header.split_once(' ')?;
        if !matches!(
            tag,
            "p" | "span"
                | "b"
                | "i"
                | "strong"
                | "em"
                | "div"
                | "button"
                | "li"
                | "h1"
                | "h2"
                | "h3"
        ) || !old[end..].starts_with(format!("</{tag}>").as_bytes())
        {
            return None;
        }
        let id = attrs
            .strip_prefix("data-metis-node-id=\"")?
            .split_once('"')?
            .0;
        Some((tag, id, before, after, end, next_end))
    }

    fn checked_child(element: ElementRef<'_>, tag: &str, before: &str) -> Option<NodeId> {
        // An edited link label would invalidate the duplicate-link index.
        if element.value().name() != tag
            || element.ancestors().filter_map(ElementRef::wrap).any(|a| {
                matches!(
                    a.value().name(),
                    "a" | "script"
                        | "style"
                        | "template"
                        | "textarea"
                        | "title"
                        | "svg"
                        | "math"
                        | "table"
                )
            })
        {
            return None;
        }
        let child = element.first_child()?;
        if child.next_sibling().is_some() || &**child.value().as_text()? != before {
            return None;
        }
        Some(child.id())
    }
}

impl Layout {
    /// A normal text node starting on an empty row has no previous word or
    /// link marker to join. Reapply the current paint and line limits on replay.
    pub(super) fn normal_node(&mut self, id: NodeId, value: &str) -> Result<()> {
        let Some(cache) = self.text_cache.clone() else {
            return self.normal(value);
        };
        if !self.painting
            || !self.line.is_empty()
            || self.cells != 0
            || !self.floats.is_empty()
            || !(8..=8192).contains(&value.len())
        {
            return self.normal(value);
        }
        let mut cache = cache.borrow_mut();
        if let Some(entry) = cache.entries.get(&id).filter(|entry| {
            entry.width == self.width
                && entry.left == self.left
                && entry.leading_space == self.space
        }) {
            for line in &entry.lines {
                self.line.clone_from(line);
                if !line.is_empty() {
                    self.record_style(0)?;
                }
                self.flush()?;
            }
            self.line.clone_from(&entry.tail);
            if !self.line.is_empty() {
                self.record_style(0)?;
            }
            self.cells = entry.cells;
            self.space = entry.space;
            self.visible_glyphs += entry.glyphs;
            #[cfg(test)]
            {
                cache.hits += 1;
            }
            return Ok(());
        }
        let start = self.page.lines.len();
        let glyphs = self.visible_glyphs;
        let leading_space = self.space;
        self.normal(value)?;
        if self.page.lines.len() - start > 32 {
            return Ok(());
        }
        if let Some(old) = cache.entries.remove(&id) {
            cache.bytes -= old.bytes();
        }
        if cache.entries.len() >= 2048 || cache.bytes >= 512 * 1024 {
            return Ok(());
        }
        let entry = Wrapped {
            width: self.width,
            left: self.left,
            leading_space,
            lines: self.page.lines[start..].to_vec(),
            tail: self.line.clone(),
            cells: self.cells,
            space: self.space,
            glyphs: self.visible_glyphs - glyphs,
        };
        let bytes = entry.bytes();
        if cache.bytes + bytes <= 512 * 1024 {
            cache.bytes += bytes;
            cache.entries.insert(id, entry);
        }
        Ok(())
    }
}

// Only cache independent text blocks. A link, form, inline style, table,
// shadow root or active sheet can make output depend on surrounding content.
struct Block {
    width: usize,
    depth: usize,
    visits: usize,
    glyphs: usize,
    lines: Vec<String>,
    runs: Vec<TextRun>,
    last: TextStyle,
    bytes: usize,
}

fn passive(element: ElementRef<'_>) -> bool {
    for (i, node) in element.descendants().enumerate() {
        if i >= 128 {
            return false;
        }
        match node.value() {
            Node::Text(_) => {}
            Node::Element(el)
                if matches!(
                    el.name(),
                    "p" | "div"
                        | "section"
                        | "article"
                        | "span"
                        | "strong"
                        | "b"
                        | "em"
                        | "i"
                        | "br"
                ) && el.attr("style").is_none()
                    && el.attr("role").is_none() => {}
            _ => return false,
        }
    }
    true
}

impl Layout {
    #[inline(never)]
    pub(super) fn try_block(
        &mut self,
        node: ego_tree::NodeRef<'_, Node>,
        depth: usize,
        parent: &crate::css::Style,
    ) -> Result<bool> {
        if self.text_cache.is_some()
            && self.nested == 0
            && self.left == 0
            && self.width == self.page_width
            && self.line.is_empty()
            && self.cells == 0
            && !self.space
            && self.hoisted.is_empty()
            && self.floats.is_empty()
            && self.sheet.plain()
            && node.value().as_element().is_some_and(|el| {
                matches!(el.name(), "div" | "section" | "article") && el.attr("style").is_none()
            })
            && parent == &crate::css::Style::default()
        {
            return self.block(node, depth, parent);
        }
        Ok(false)
    }

    fn block(
        &mut self,
        node: ego_tree::NodeRef<'_, Node>,
        depth: usize,
        parent: &crate::css::Style,
    ) -> Result<bool> {
        let id = node.id();
        let shared = self.text_cache.clone().expect("enabled cache");
        {
            let mut cache = shared.borrow_mut();
            if let Some(block) = cache
                .blocks
                .get(&id)
                .filter(|b| b.width == self.width && b.depth == depth)
            {
                self.visited += block.visits;
                if self.visited > super::MAX_NODES {
                    anyhow::bail!("DOM complexity limit exceeded");
                }
                if self.page.runs.len() + block.runs.len() > 100_000 {
                    anyhow::bail!("Style complexity limit exceeded");
                }
                let offset = self.page.lines.len();
                for line in &block.lines {
                    self.line.clone_from(line);
                    self.flush()?;
                }
                self.page
                    .runs
                    .extend(block.runs.iter().cloned().map(|mut run| {
                        run.line += offset;
                        run
                    }));
                self.visible_glyphs += block.glyphs;
                self.style.clone_from(&block.last);
                self.painting = true;
                #[cfg(test)]
                {
                    cache.block_hits += 1;
                }
                return Ok(true);
            }
            if let Some(old) = cache.blocks.remove(&id) {
                cache.bytes -= old.bytes;
            }
            if cache.blocks.len() >= 512 || cache.bytes >= 512 * 1024 {
                drop(cache);
                return Ok(false);
            }
        }
        if !passive(ElementRef::wrap(node).expect("block element")) {
            return Ok(false);
        }
        let start = self.page.lines.len();
        let first_run = self.page.runs.len();
        let glyphs = self.visible_glyphs;
        let visits = self.visited;
        // The block replaces per-node wrap entries for this subtree.
        self.text_cache = None;
        let result = self.walk(node, depth, parent);
        self.text_cache = Some(shared.clone());
        result?;
        let lines = &self.page.lines[start..];
        let runs = &self.page.runs[first_run..];
        if lines.is_empty() || lines.len() > 64 || !self.line.is_empty() || !self.painting {
            return Ok(true);
        }
        let bytes = std::mem::size_of::<Block>()
            + std::mem::size_of_val(lines)
            + std::mem::size_of_val(runs)
            + lines.iter().map(String::len).sum::<usize>();
        let mut cache = shared.borrow_mut();
        if bytes + cache.bytes <= 512 * 1024 {
            let runs = runs
                .iter()
                .cloned()
                .map(|mut run| {
                    run.line -= start;
                    run
                })
                .collect();
            cache.blocks.insert(
                id,
                Block {
                    width: self.width,
                    depth,
                    visits: self.visited - visits,
                    glyphs: self.visible_glyphs - glyphs,
                    lines: lines.to_vec(),
                    runs,
                    last: self.style.clone(),
                    bytes,
                },
            );
            cache.bytes += bytes;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{render_parsed, render_with_policy};
    const URL: &str = "https://fixture.invalid/";

    fn compare(parsed: &ParsedDocument, html: &str, width: usize) {
        let page = render_parsed(
            parsed,
            width,
            crate::css_import::Sources {
                raw: &Default::default(),
                expanded: &Default::default(),
            },
            URL,
            &[],
        )
        .unwrap();
        let fresh =
            render_with_policy(html.as_bytes(), width, &Default::default(), URL, &[]).unwrap();
        assert_eq!(
            serde_json::to_value(page).unwrap(),
            serde_json::to_value(fresh).unwrap()
        );
    }

    #[test]
    fn wraps_styles_and_links_match_fresh_pages_after_text_updates_and_resizes() {
        let mut html = r#"<style>p{color:red;margin-left:2ch} @media (max-width:500px){p{color:blue}}</style>
            <p data-metis-node-id="3">First version</p>
            <p data-metis-node-id="4">Long unchanged string with Unicode 日本語 and 👋🏽 and text which wraps across rows <b>tail</b></p>
            <a data-metis-node-id="5" href="/end">End</a>"#.to_owned();
        let mut tree = ParsedDocument::parse_snapshot(html.as_bytes(), Default::default()).unwrap();
        compare(&tree, &html, 40);
        let mut previous = "First version";
        for (value, width) in [
            (
                "A much longer string with 日本語 and words which wrap to a second line",
                40,
            ),
            ("fixed", 90),
            ("fixed position", 90),
            ("   短い   ", 40),
        ] {
            let new = html.replacen(previous, value, 1);
            assert!(tree.update_snapshot(html.as_bytes(), new.as_bytes()));
            compare(&tree, &new, width);
            html = new;
            previous = value;
        }
        assert!(tree.text_cache.as_ref().unwrap().borrow().hits >= 2);
    }

    #[test]
    fn ambiguous_or_oversized_edits_leave_the_tree_unchanged() {
        let html = r#"<style>p{color:red}</style><p data-metis-node-id="1">original</p><a href="/x"><span data-metis-node-id="2">anchor label</span></a>"#;
        let mut tree = ParsedDocument::parse_snapshot(html.as_bytes(), Default::default()).unwrap();
        compare(&tree, html, 40);
        for new in [
            html.replace("original", "&lt;"),
            html.replace("original", ""),
            html.replace("original", "   "),
            html.replace("original", "<i>new</i>"),
            html.replace("original", &"a".repeat(512 * 1024)),
            html.replace("original", "new").replace("label", "title"),
            html.replace("original", "new").replace("<p ", "<p hidden "),
            html.replace("anchor label", "another label"),
            html.replace("red", "blue"),
        ] {
            assert!(!tree.update_snapshot(html.as_bytes(), new.as_bytes()));
        }
        compare(&tree, html, 40);
    }

    #[test]
    fn ordinary_html_cannot_enable_snapshot_features_with_data_attributes() {
        let html = br#"<style data-metis-scope="1">p{display:none}</style><p data-metis-node-id="2">Hidden</p>"#;
        let mut tree = ParsedDocument::parse(html, Default::default()).unwrap();
        assert!(!tree.update_snapshot(
            html,
            String::from_utf8_lossy(html)
                .replace("Hidden", "New")
                .as_bytes()
        ));
        let page = render_with_policy(html, 80, &Default::default(), URL, &[]).unwrap();
        assert!(!page.text().contains("Hidden"));
    }

    #[test]
    fn batch_edits_reuse_unaffected_blocks_and_rebase_styled_rows() {
        let html = r#"<section><p data-metis-node-id="2">Heading</p><p data-metis-node-id="3">Value</p></section><article><p>Untouched <b>太陽</b> and some text wrapping here</p><p>Another line</p></article><div><a href="/x">Link</a></div>"#;
        let mut tree = ParsedDocument::parse_snapshot(html.as_bytes(), Default::default()).unwrap();
        compare(&tree, html, 21);
        let cache = tree.text_cache.as_ref().unwrap().clone();
        assert_eq!(cache.borrow().blocks.len(), 2);
        let changed = html
            .replace("Heading", "This longer heading will shift the rows below")
            .replace("Value", "Mặt trời");
        assert!(tree.update_snapshot(html.as_bytes(), changed.as_bytes()));
        assert_eq!(cache.borrow().blocks.len(), 1);
        compare(&tree, &changed, 21);
        assert_eq!(cache.borrow().block_hits, 1);
        compare(&tree, &changed, 75);
        assert_eq!(cache.borrow().block_hits, 1);
        compare(&tree, &changed, 75);
        assert_eq!(cache.borrow().block_hits, 3);
    }

    #[test]
    fn failed_batch_never_partially_updates_cached_blocks() {
        let html = (1..=33)
            .map(|i| format!(r#"<section><p data-metis-node-id="{i}">old{i}</p></section>"#))
            .collect::<String>();
        let mut tree = ParsedDocument::parse_snapshot(html.as_bytes(), Default::default()).unwrap();
        compare(&tree, &html, 41);
        let edits = html.replace("old", "new");
        assert!(!tree.update_snapshot(html.as_bytes(), edits.as_bytes()));
        for bad in ["<b>Other</b>", "&amp;", ""] {
            let edits = html
                .replace("old1<", "changed<")
                .replace("old2<", &format!("{bad}<"));
            assert!(!tree.update_snapshot(html.as_bytes(), edits.as_bytes()));
            compare(&tree, &html, 41);
        }
        let valid = html.replacen("old", "new", 32);
        assert!(tree.update_snapshot(html.as_bytes(), valid.as_bytes()));
        compare(&tree, &valid, 41);
    }

    #[test]
    fn block_cache_does_not_override_media_rules_or_inline_styles() {
        let html = r#"<style>@media (min-width:640px){b{display:none}}</style><section><b>Wide hidden</b></section><div><b style="color:red">Painted</b></div>"#;
        let tree = ParsedDocument::parse_snapshot(html.as_bytes(), Default::default()).unwrap();
        compare(&tree, html, 40);
        assert_eq!(tree.text_cache.as_ref().unwrap().borrow().blocks.len(), 1);
        compare(&tree, html, 100);
        compare(&tree, html, 40);
    }
}
