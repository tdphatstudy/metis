//! Link numbering and repeated labels in terminal layout.
use super::{action_label_for, safe_text, ElementRef, Html, Layout, Link, Node, NodeRef};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Index {
    pub(super) texts: HashSet<String>,
    // A handler may prevent navigation, so a plain neighbor must remain
    // reachable even when only the first of two links handles clicks.
    interactive: HashSet<String>,
}

impl Index {
    pub(super) fn new(document: &Html) -> Self {
        let mut index = Self::default();
        for node in document.tree.nodes() {
            let Some(element) = ElementRef::wrap(node) else {
                continue;
            };
            let el = element.value();
            if el.name() != "a" {
                continue;
            }
            if let Some(href) = el.attr("href") {
                if href.len() <= 8192
                    && ["data-metis-click", "onclick", "download"]
                        .iter()
                        .any(|name| el.attr(name).is_some())
                {
                    index.interactive.insert(href.to_owned());
                }
            }
            // A thumbnail whose alt text repeats its title can take one cell.
            if index.texts.len() < 4096 {
                let text = crate::html_tree::text(element)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if text.chars().count() >= 12 {
                    index.texts.insert(text);
                }
            }
        }
        index
    }
}

/// Whether following this address loads something, rather than running a page script.
fn navigates(href: &str) -> bool {
    let href = href.trim();
    !href.is_empty()
        && !href.starts_with('#')
        && !href.to_ascii_lowercase().starts_with("javascript:")
}
/// An image with a description (or a labelled icon) says something of its own.
/// Many neighbours with one address (a wall of sponsors, all leading to the donation page) are
/// separate entries, unlike the two or three links that make up one search result.
fn in_link_list(node: NodeRef<'_, Node>, href: &str) -> bool {
    node.ancestors()
        .take(8)
        .map(|parent| {
            parent
                .descendants()
                .take(512)
                .filter_map(|child| child.value().as_element())
                .filter(|e| e.name() == "a" && e.attr("href") == Some(href))
                .take(5)
                .count()
        })
        .find(|&count| count > 1)
        .is_some_and(|count| count > 4)
}
fn has_named_child(element: ElementRef<'_>) -> bool {
    element
        .descendants()
        .filter_map(|d| d.value().as_element())
        .any(|e| {
            [
                super::alt_text(e).filter(|alt| *alt != super::ICON_MARK),
                e.attr("aria-label"),
                e.attr("title"),
            ]
            .iter()
            .any(|name| name.is_some_and(|v| !v.trim().is_empty()))
        })
}
impl Layout {
    /// An anchor that points where the link just before it already did, such as the title, address
    /// and snippet of one search result. It keeps its text; a second number for the same page would
    /// only add noise and lengthen Tab navigation. Script-driven anchors ("#") are never merged.
    #[inline(never)]
    pub(super) fn repeats_previous_link(&self, node: NodeRef<'_, Node>) -> bool {
        self.page.links.last().is_some_and(|previous| {
            self.page.lines.len().saturating_sub(previous.line) <= 4
                && repeats_link(&self.link_index, previous, node)
        })
    }
    #[inline(never)]
    pub(super) fn icon_twin(&self, node: NodeRef<'_, Node>) -> bool {
        is_icon_twin(&self.link_index, node)
    }
}

/// Whether `node` leads where `previous`, a link shortly before it, already does, and has nothing
/// that would make it a link of its own.
pub(super) fn repeats_link(index: &Index, previous: &Link, node: NodeRef<'_, Node>) -> bool {
    let href = ElementRef::wrap(node)
        .and_then(|e| e.value().attr("href"))
        .unwrap_or_default();
    !previous.click_only
        && previous.form.is_none()
        && previous.download.is_none()
        && navigates(href)
        && !index.interactive.contains(href)
        && previous.target == safe_text(href).replace(['\n', '\t'], "")
        && ElementRef::wrap(node).is_some_and(|e| {
            e.value().attr("download").is_none()
                && action_label_for(e).is_none()
                && !has_named_child(e)
        })
        && !in_link_list(node, href)
}

/// An unnamed icon link (a site logo beside a result) whose text link to the same address is
/// close by in the document. The text link is the one worth numbering.
pub(super) fn is_icon_twin(index: &Index, node: NodeRef<'_, Node>) -> bool {
    let Some(element) = ElementRef::wrap(node) else {
        return false;
    };
    let href = element.value().attr("href").unwrap_or_default();
    if !navigates(href)
        || index.interactive.contains(href)
        || action_label_for(element).is_some()
        || !crate::html_tree::text(element).trim().is_empty()
        || has_named_child(element)
    {
        return false;
    }
    let near = |parent: &NodeRef<'_, Node>| {
        parent
            .value()
            .as_element()
            .is_some_and(|e| !matches!(e.name(), "body" | "html"))
    };
    node.ancestors().take(2).take_while(near).any(|parent| {
        parent
            .descendants()
            .take(64)
            .filter_map(ElementRef::wrap)
            .any(|e| {
                e.value().name() == "a"
                    && e.id() != node.id()
                    && e.value().attr("href") == Some(href)
                    && !crate::html_tree::text(e).trim().is_empty()
            })
    })
}
