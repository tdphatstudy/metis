//! Scraper represents HTML template contents as an attached internal fragment.
//! That fragment is not part of the active document tree.
use ego_tree::NodeRef;
use scraper::{ElementRef, Node};

pub(crate) fn active(node: ElementRef<'_>) -> bool {
    active_node(*node)
}

fn active_node(node: NodeRef<'_, Node>) -> bool {
    !node.ancestors().any(|ancestor| {
        matches!(ancestor.value(), Node::Fragment)
            && ancestor
                .parent()
                .and_then(ElementRef::wrap)
                .is_some_and(|host| {
                    host.value().name() == "template"
                        && &*host.value().name.ns == "http://www.w3.org/1999/xhtml"
                })
    })
}

pub(crate) fn text(node: ElementRef<'_>) -> String {
    node.descendants()
        .filter(|node| active_node(*node))
        .filter_map(|node| node.value().as_text().map(|text| &**text))
        .collect()
}

/// Layout and the JavaScript realm must agree on the first eligible base.
/// A denied first href does not allow a later element to take its place.
pub(crate) fn base_href(document: &scraper::Html) -> Option<&str> {
    document
        .select(&scraper::Selector::parse("base[href]").expect("static selector"))
        .find(|node| &*node.value().name.ns == "http://www.w3.org/1999/xhtml" && active(*node))
        .and_then(|node| node.value().attr("href"))
}
