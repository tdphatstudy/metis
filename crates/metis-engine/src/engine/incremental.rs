//! Reuse work between snapshots from the same VM. The byte comparison is
//! conservative: any ambiguity leaves the normal HTML parser in charge.
use super::{Layout, ParsedDocument, Result};
use ego_tree::NodeId;
use scraper::{ElementRef, Node};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Default)]
pub(super) struct TextCache {
    entries: HashMap<NodeId, Wrapped>,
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
        let mut parsed = Self::parse(html, mode)?;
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
        let Some((id, value)) = self.text_edit(old, new) else {
            return false;
        };
        let mut node = self.document.tree.get_mut(id).expect("validated text node");
        let Node::Text(text) = node.value() else {
            return false;
        };
        text.text = value.into();
        self.bytes = new.len();
        self.may_have_fixed = std::str::from_utf8(new).is_ok_and(|s| s.contains("fixed"));
        let mut cache = cache.borrow_mut();
        if let Some(old) = cache.entries.remove(&id) {
            cache.bytes -= old.bytes();
        }
        true
    }

    fn text_edit<'a>(&self, old: &[u8], new: &'a [u8]) -> Option<(NodeId, &'a str)> {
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
        let next_end = new.len().checked_sub(old.len() - end)?;
        if new.get(next_end..)? != &old[end..] {
            return None;
        }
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
        let element = self
            .document
            .tree
            .nodes()
            .filter_map(ElementRef::wrap)
            .find(|el| el.value().attr("data-metis-node-id") == Some(id))?;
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
        Some((child.id(), after))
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
}
