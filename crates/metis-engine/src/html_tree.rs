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
/// Elements that have no content and no end tag.
pub(crate) fn is_void(name: &str) -> bool {
    matches!(
        name,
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
}

pub(crate) fn base_href(document: &scraper::Html) -> Option<&str> {
    document
        .select(&scraper::Selector::parse("base[href]").expect("static selector"))
        .find(|node| &*node.value().name.ns == "http://www.w3.org/1999/xhtml" && active(*node))
        .and_then(|node| node.value().attr("href"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptKind {
    Classic,
    Module,
}
/// Whether an address or element of this type is JavaScript: the names the HTML standard lists.
pub fn javascript_type(kind: &str) -> bool {
    let kind = kind.to_ascii_lowercase();
    matches!(
        kind.as_str(),
        "text/javascript"
            | "application/javascript"
            | "application/x-javascript"
            | "text/ecmascript"
            | "application/ecmascript"
            | "application/x-ecmascript"
            | "text/jscript"
            | "text/livescript"
            | "text/x-javascript"
            | "text/x-ecmascript"
    ) || kind
        .strip_prefix("text/javascript1.")
        .is_some_and(|version| matches!(version, "0" | "1" | "2" | "3" | "4" | "5"))
}
/// How a `script` element runs, or `None` for one that never does: data in a script tag, and a
/// `nomodule` script, which is there for browsers without modules.
pub fn script_kind(script: &scraper::node::Element) -> Option<ScriptKind> {
    let kind = match (script.attr("type"), script.attr("language")) {
        (Some(""), _) | (None, None | Some("")) => "text/javascript".into(),
        (Some(kind), _) => kind.trim().to_owned(),
        (None, Some(language)) => format!("text/{language}"),
    };
    if kind.eq_ignore_ascii_case("module") {
        Some(ScriptKind::Module)
    } else {
        (javascript_type(&kind) && script.attr("nomodule").is_none()).then_some(ScriptKind::Classic)
    }
}
