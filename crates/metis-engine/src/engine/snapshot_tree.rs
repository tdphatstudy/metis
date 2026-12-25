//! Builds the layout tree from the markup of a script's DOM, node for node.
//!
//! An HTML parser would not do: scripts may put a button in a button, a link in a link or a
//! block in a paragraph, and the parser takes such markup apart, which throws whatever follows
//! out of its column. The snapshot writer closes every element and escapes all text, so
//! reading it back needs no such rules.
use ego_tree::NodeId;
use scraper::{node::Element, node::Text, Html, Node};
use std::borrow::Cow;

const HTML: &str = "http://www.w3.org/1999/xhtml";
const SVG: &str = "http://www.w3.org/2000/svg";
const MATH: &str = "http://www.w3.org/1998/Math/MathML";
/// The writer stops at 256.
const MAX_DEPTH: usize = 300;

/// `None` when this is not what the snapshot writer makes.
pub(super) fn read(markup: &str) -> Option<Html> {
    // The name types belong to a crate that is not ours to name; start from one of its values.
    let seed = Html::parse_fragment("<br>")
        .tree
        .nodes()
        .find_map(|node| Some(node.value().as_element()?.name.clone()))?;
    let mut html = Html::new_document();
    // Open elements, with the name that closes each and the namespace of its children.
    let mut open: Vec<(NodeId, &str, &str)> = Vec::new();
    let mut rest = markup;
    while !rest.is_empty() {
        let parent = open
            .last()
            .map_or_else(|| html.tree.root().id(), |(id, ..)| *id);
        let Some(tag) = rest.strip_prefix('<') else {
            let end = rest.find('<').unwrap_or(rest.len());
            append_text(&mut html, parent, &unescape(&rest[..end]))?;
            rest = &rest[end..];
            continue;
        };
        if let Some(closing) = tag.strip_prefix('/') {
            let (name, after) = closing.split_once('>')?;
            if open.pop()?.1 != name {
                return None;
            }
            rest = after;
            continue;
        }
        let end = tag.find([' ', '>'])?;
        let qualified = &tag[..end];
        if qualified.is_empty() || !qualified.bytes().all(name_byte) {
            return None;
        }
        let inherited = open.last().map_or(HTML, |(.., space)| *space);
        let space = match qualified {
            "svg" => SVG,
            "math" => MATH,
            _ => inherited,
        };
        let foreign = space != HTML;
        let (prefix, local) = match qualified.split_once(':') {
            Some((prefix, local)) if foreign => (Some(prefix), local),
            _ => (None, qualified),
        };
        let named = |prefix: Option<&str>, local: &str, space: &str| {
            let mut name = seed.clone();
            name.prefix = prefix.map(Into::into);
            name.ns = space.into();
            name.local = if foreign {
                local.into()
            } else {
                local.to_ascii_lowercase().into()
            };
            name
        };
        let mut element = Element::new(named(prefix, local, space), Vec::new());
        rest = &tag[end..];
        while let Some(attribute) = rest.strip_prefix(' ') {
            let end = attribute.find(['=', ' ', '>'])?;
            let key = &attribute[..end];
            if key.is_empty() || !key.bytes().all(name_byte) {
                return None;
            }
            // A mark of the writer's own has no value.
            let (value, after) = match attribute[end..].strip_prefix('=') {
                Some(quoted) => quoted.strip_prefix('"')?.split_once('"')?,
                None => ("", &attribute[end..]),
            };
            let name = match key.split_once(':') {
                Some(("xlink", local)) if foreign => {
                    named(Some("xlink"), local, "http://www.w3.org/1999/xlink")
                }
                _ => named(None, key, ""),
            };
            element.attrs.push((name, (&*unescape(value)).into()));
            rest = after;
        }
        rest = rest.strip_prefix('>')?;
        element.attrs.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        element.attrs.dedup_by(|a, b| a.0 == b.0);
        let id = html
            .tree
            .get_mut(parent)?
            .append(Node::Element(element))
            .id();
        if qualified.eq_ignore_ascii_case("style") {
            // Its text is written as it stands, without any `<`.
            let end = rest.find('<')?;
            append_text(&mut html, id, &rest[..end])?;
            rest = &rest[end..];
        }
        if !crate::html_tree::is_void(qualified) {
            if open.len() >= MAX_DEPTH {
                return None;
            }
            let inside = match local {
                "foreignObject" | "desc" | "title" | "annotation-xml" if foreign => HTML,
                _ => space,
            };
            open.push((id, qualified, inside));
        }
    }
    let root = html
        .tree
        .root()
        .children()
        .find_map(scraper::ElementRef::wrap)?;
    let whole = root.value().name() == "html"
        && root
            .children()
            .filter_map(scraper::ElementRef::wrap)
            .any(|child| child.value().name() == "body");
    (open.is_empty() && whole).then_some(html)
}

fn name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':')
}

/// Neighbouring text nodes become one, as they do in parsed pages.
fn append_text(html: &mut Html, parent: NodeId, text: &str) -> Option<()> {
    if text.is_empty() {
        return Some(());
    }
    let mut parent = html.tree.get_mut(parent)?;
    if let Some(mut last) = parent.last_child() {
        if let Node::Text(before) = last.value() {
            before.text.push_slice(text);
            return Some(());
        }
    }
    parent.append(Node::Text(Text { text: text.into() }));
    Some(())
}

/// The four references the writer uses.
fn unescape(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (sign, length) = [
            ("&amp;", '&'),
            ("&lt;", '<'),
            ("&gt;", '>'),
            ("&quot;", '"'),
        ]
        .into_iter()
        .find(|(reference, _)| rest.starts_with(reference))
        .map_or(('&', 1), |(reference, sign)| (sign, reference.len()));
        out.push(sign);
        rest = &rest[length..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::read;

    fn page(body: &str) -> String {
        format!("<html data-metis-node-id=\"1\"><head></head><body>{body}</body></html>")
    }

    #[test]
    fn what_a_parser_would_take_apart_stays_nested() {
        let markup = page(
            "<div id=\"a\"><div id=\"b\"><button>One<div><button>Two</button></div></button>\
             <a href=\"/1\">L<div><a href=\"/2\">M</a></div></a><p>x<div>y</div></p></div><i>after</i></div>",
        );
        assert_eq!(read(&markup).unwrap().html(), markup);
        // The parser moves the last word out of the outer box.
        assert_ne!(scraper::Html::parse_document(&markup).html(), markup);
    }

    #[test]
    fn plain_pages_read_the_same_as_with_the_parser() {
        let markup = page(
            "<p class=\"x y\" title=\"a &quot;b&quot; &amp;amp; c\">1 &lt; 2 &amp; 3 &gt; 2<br>next</p>\
             <style>p::before{content:\"&amp;\"}</style><textarea>a &lt;b&gt;</textarea>\
             <table><tbody><tr><td>cell</td></tr></tbody></table><img src=\"/p.png\" data-metis-load=\"\">\
             <svg viewBox=\"0 0 1 1\"><linearGradient id=\"g\"></linearGradient><use xlink:href=\"#g\"></use>\
             <foreignObject><p>in</p></foreignObject></svg><math><mi>x</mi></math>",
        );
        let parsed = scraper::Html::parse_document(&markup);
        let direct = read(&markup).unwrap();
        assert_eq!(direct.html(), parsed.html());
        assert_eq!(direct.tree, parsed.tree);
    }

    #[test]
    fn marks_without_a_value_are_kept() {
        let html = read(&page(
            "<b data-metis-click class=\"k\">x</b><i data-metis-load>y</i>",
        ));
        let html = html.unwrap().html();
        assert!(
            html.contains("<b data-metis-click=\"\" class=\"k\">")
                || html.contains("class=\"k\" data-metis-click=\"\""),
            "{html}"
        );
        assert!(html.contains("<i data-metis-load=\"\">y</i>"), "{html}");
    }

    #[test]
    fn anything_else_is_left_to_the_parser() {
        for markup in [
            "<p>no root",
            "<html><body><p>open</body></html>",
            "<html><body></body>",
            "<html><body><!-- c --></body></html>",
            "<html><body><p class=x>t</p></body></html>",
            "<html><head></head></html>",
            "<html><body><p class=\"x>t</p></body></html>",
            "</p>",
            "<",
            "<html><body><style>p{}",
        ] {
            assert!(read(markup).is_none(), "{markup}");
        }
        let deep = page(&format!("{}{}", "<b>".repeat(400), "</b>".repeat(400)));
        assert!(read(&deep).is_none());
    }
}
