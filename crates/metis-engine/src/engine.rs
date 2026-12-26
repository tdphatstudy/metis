//! Terminal layout owned by Metis. HTML parsing is delegated to html5ever via scraper.
mod document;
mod fixed;
mod flex;
// Set while a frame written into a page is being laid out, so that its own are left alone.
thread_local!(static INSIDE_FRAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
mod flow;
mod fragment;
mod generated;
mod grid;
mod incremental;
mod links;
mod page;
mod postprocess;
mod reader;
use postprocess::{
    action_marker, compact_blank_runs, drop_empty_bullets, drop_invisible_text_colors,
    join_stranded_markers,
};
mod scopes;
mod sizing;
mod snapshot_tree;
mod table;
use table::Cells;
#[cfg(test)]
mod box_tests;
#[cfg(test)]
mod tests;
mod text;
use anyhow::{bail, Result};
pub use document::*;
use ego_tree::NodeRef;
pub use flow::{DRAWING, UNNAMED};
pub use page::*;
use scraper::{node::Node, ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub const MAX_INPUT: usize = crate::limits::ResourceMode::Standard.page_bytes_ceiling();
pub const MAX_OUTPUT: usize = 8_000_000;
pub const MAX_NODES: usize = 50_000;
/// Page console output kept for diagnostics.
pub const CONSOLE_LINES: usize = 200;
pub const CONSOLE_WIDTH: usize = 500;
pub const MAX_LINES: usize = 30_000;
/// Rows at the end of a page that may be drawn pinned to the bottom of the screen.
pub const MAX_DOCK_ROWS: usize = 8;

/// Per-item placement inside a laid-out row: `halign` overrides the cell's
/// horizontal alignment (0 start, 1 centre, 2 end), `valign` is `align-items`.
#[derive(Clone, Copy, Default)]
struct Place {
    halign: Option<u8>,
    valign: crate::css::Align,
}
/// Words up to this many cells are never split by a narrow CSS width.
const WORD_FLOOR: usize = 18;
fn skips_layout(element: ElementRef<'_>) -> bool {
    match element.value().name() {
        "head" | "script" | "style" | "template" | "iframe" | "noscript" => true,
        // A drawing's name and description are never drawn. A control that has no other name
        // still takes it (`action_label_for`).
        "title" | "desc" => element
            .parent()
            .and_then(ElementRef::wrap)
            .is_some_and(|parent| matches!(parent.value().name(), "svg" | "g" | "path")),
        // Parts of a drawing kept for other parts to refer to.
        "defs" | "mask" | "clipPath" | "clippath" | "symbol" | "marker" | "pattern" => element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .any(|parent| parent.value().name() == "svg"),
        _ => false,
    }
}

/// The name of a checkbox that a page announces as a button: a menu toggle
/// drawn through its label, whose empty box tells the reader nothing.
fn menu_toggle_name(element: ElementRef<'_>) -> Option<&str> {
    let el = element.value();
    (el.name() == "input"
        && el
            .attr("type")
            .is_some_and(|kind| kind.eq_ignore_ascii_case("checkbox"))
        && el.attr("role") == Some("button"))
    .then(|| el.attr("aria-label"))
    .flatten()
    .filter(|name| !name.trim().is_empty())
}

/// The menu toggle right before a label that only repeats its name: the same
/// words, or a label the page itself hides from assistive technology.
fn toggle_named_by(label: ElementRef<'_>) -> Option<ElementRef<'_>> {
    if label.value().name() != "label" {
        return None;
    }
    let id = label.value().attr("for")?;
    let toggle = label.prev_siblings().find_map(ElementRef::wrap)?;
    let name = menu_toggle_name(toggle).filter(|_| toggle.value().attr("id") == Some(id))?;
    let words = |text: &str| {
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    (label.value().attr("aria-hidden") == Some("true")
        || words(&crate::html_tree::text(label)) == words(name))
    .then_some(toggle)
}

/// What a page draws as a control without using one: `<div role=button>`, `<span onclick>`. The
/// runtime marks an element whose click a script hears, and the root when the document hears
/// them all. The role of an element, its place in the tab order or the pointer it shows tell a
/// control from text that only listens in. A wrapper around real controls is not one.
fn scripted_control(element: ElementRef<'_>, css: &crate::css::Style) -> bool {
    const NODES: usize = 256;
    const CHARS: usize = 300;
    type Element = scraper::node::Element;
    let marked = |el: &Element| el.attr("data-metis-click").is_some();
    let native = |el: &Element| match el.name() {
        "a" => el.attr("href").is_some(),
        "button" | "input" | "select" | "textarea" | "summary" | "video" | "iframe" => true,
        _ => false,
    };
    let named = |el: &Element| {
        marked(el)
            && el.attr("role").is_some_and(|role| {
                CONTROL_ROLES
                    .iter()
                    .any(|kind| role.eq_ignore_ascii_case(kind))
            })
    };
    let el = element.value();
    let role = named(el);
    let focusable = || {
        let index = el
            .attr("tabindex")
            .and_then(|index| index.trim().parse().ok());
        index.is_some_and(|index: i32| index >= 0)
    };
    // One listener further up can serve many: each shows a pointer of its own.
    let heard = || {
        let mut parents = element.ancestors().take(64).filter_map(ElementRef::wrap);
        css.pointer_starts && parents.any(|parent| marked(parent.value()))
    };
    let own = marked(el) && (css.pointer || el.attr("onclick").is_some() || focusable());
    if !(role || own || heard())
        || native(el)
        || matches!(el.name(), "html" | "body" | "form" | "label" | "option")
        || el
            .attr("aria-disabled")
            .is_some_and(|value| value.eq_ignore_ascii_case("true"))
    {
        return false;
    }
    let inside = element
        .ancestors()
        .take(64)
        .filter_map(ElementRef::wrap)
        .any(|parent| {
            let parent = parent.value();
            native(parent) || parent.name() == "label" || !role && named(parent)
        });
    if inside {
        return false;
    }
    let mut nodes = element.descendants().skip(1);
    let (mut chars, mut shows) = (0, action_label_for(element).is_some());
    for node in nodes.by_ref().take(NODES) {
        if let Node::Text(text) = node.value() {
            chars += text.trim().chars().count();
        } else if let Some(child) = node.value().as_element() {
            if native(child) || named(child) || !role && marked(child) {
                return false;
            }
            shows |= child.name() == "img";
        }
        if chars > CHARS {
            return false;
        }
    }
    nodes.next().is_none() && (shows || chars > 0)
}

/// As in `controlRoles` of the runtime, which marks these wherever their listener is.
const CONTROL_ROLES: [&str; 11] = [
    "button",
    "link",
    "tab",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "option",
    "checkbox",
    "radio",
    "switch",
    "treeitem",
];

/// The state of a box or switch that the page draws by itself.
fn drawn_state(element: ElementRef<'_>) -> &'static str {
    let el = element.value();
    let ticks = el.attr("role").is_some_and(|role| {
        let role = role.trim();
        ["checkbox", "radio", "switch"]
            .iter()
            .any(|kind| role.eq_ignore_ascii_case(kind))
            || role.eq_ignore_ascii_case("menuitemcheckbox")
            || role.eq_ignore_ascii_case("menuitemradio")
    });
    match el.attr("aria-checked").filter(|_| ticks) {
        Some("true") => "[x] ",
        Some("mixed") => "[-] ",
        Some(_) => "[ ] ",
        None => "",
    }
}

fn action_label_for(element: ElementRef<'_>) -> Option<&str> {
    element
        .value()
        .attr("aria-label")
        .filter(|label| !label.trim().is_empty())
        .or_else(|| element.value().attr("title"))
        .or_else(|| drawn_name(element))
}

/// The `<title>` of an icon that is all an action shows.
fn drawn_name(element: ElementRef<'_>) -> Option<&str> {
    element
        .descendants()
        .filter_map(ElementRef::wrap)
        .take(64)
        .find(|title| title.value().name() == "title" && skips_layout(*title))?
        .text()
        .map(str::trim)
        .find(|text| !text.is_empty())
}

/// A readable stand-in for a link that paints no text at all (a bare thumbnail or icon): the last
/// path segment of its address, or its host, so the numbered action says where it goes.
fn href_label(target: &str) -> Option<String> {
    let target = target.trim();
    if target.is_empty()
        || target.starts_with('#')
        || target.to_ascii_lowercase().starts_with("javascript:")
    {
        return None;
    }
    let rest = target.split_once("://").map_or(target, |(_, rest)| rest);
    let (host, path) = match target.contains("://") {
        true => rest.split_once('/').unwrap_or((rest, "")),
        false => ("", rest),
    };
    let path = path.split(['?', '#']).next().unwrap_or("");
    let segment = path.rsplit('/').find(|part| !part.is_empty());
    let text = match segment {
        Some(part) => part.rsplit_once('.').map_or(part, |(stem, ext)| {
            if ext.len() <= 5 && !stem.is_empty() {
                stem
            } else {
                part
            }
        }),
        None => host.trim_start_matches("www."),
    };
    let text: String = text
        .chars()
        .map(|c| if matches!(c, '-' | '_' | '+') { ' ' } else { c })
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    let text = text.trim();
    (text.chars().any(char::is_alphanumeric)).then(|| text.to_owned())
}

/// True when `word` has a place to break that is not its last character.
fn has_break_point(word: &str) -> bool {
    word.char_indices()
        .any(|(at, c)| matches!(c, '/' | '-' | '_' | '.') && at + c.len_utf8() < word.len())
}

/// Splits after each `/`, `-`, `_` or `.` that is followed by something, keeping the separator
/// with the text before it. A separator run such as `--` or `./` stays together.
fn break_pieces(word: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut chars = word.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if matches!(c, '/' | '-' | '_' | '.') {
            let end = at + c.len_utf8();
            let next_is_separator = chars
                .peek()
                .is_some_and(|(_, n)| matches!(n, '/' | '-' | '_' | '.'));
            if end < word.len() && !next_is_separator {
                pieces.push(&word[start..end]);
                start = end;
            }
        }
    }
    pieces.push(&word[start..]);
    pieces
}

#[inline(never)]
fn painted_label(label: &str, node: NodeRef<'_, Node>) -> String {
    if label.is_empty() {
        // Only icon links get an invented name: a bare box (a vote arrow, a spacer) is better
        // left as its marker than padded with a word that wraps a narrow cell onto a second row.
        let icon = node.descendants().any(|d| {
            matches!(
                d.value().as_element().map(|e| e.name()),
                Some("img" | "svg" | "i" | "picture")
            )
        });
        if !icon {
            return String::new();
        }
        return ElementRef::wrap(node)
            .and_then(|e| e.value().attr("href"))
            .and_then(href_label)
            .unwrap_or_default();
    }
    label.chars().take(160).collect()
}

/// What a closed drop-down shows: its current choice, not every option it offers.
fn select_text(element: ElementRef<'_>) -> String {
    let options = || {
        element
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter(|e| e.value().name() == "option")
    };
    let chosen: Vec<_> = options()
        .filter(|e| e.value().attr("selected").is_some())
        .collect();
    let multiple = element.value().attr("multiple").is_some();
    let label = |option: ElementRef<'_>| {
        option.value().attr("label").map_or_else(
            || {
                crate::html_tree::text(option)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            },
            str::to_owned,
        )
    };
    let text = if multiple {
        chosen
            .into_iter()
            .take(8)
            .map(label)
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        chosen
            .last()
            .copied()
            .or_else(|| {
                if element.value().attr("data-metis-no-selection").is_some() {
                    None
                } else {
                    options().find(|option| crate::forms::enabled_option(*option))
                }
            })
            .map(label)
            .unwrap_or_default()
    };
    safe_text(&text.chars().take(80).collect::<String>())
}

struct Layout {
    page: Page,
    line: String,
    cells: usize,
    width: usize,
    /// The terminal width: the most any table may spread to when its container is narrower.
    page_width: usize,
    /// Cells (table, flex, grid) currently being laid out: boxes inside one must stay in it.
    nested: usize,
    link_index: std::rc::Rc<links::Index>,
    text_cache: Option<std::rc::Rc<std::cell::RefCell<incremental::TextCache>>>,
    left: usize,
    space: bool,
    visited: usize,
    visible_glyphs: usize,
    // Unlike the source list this counts visible players without a URL too.
    video_labels: usize,
    /// Documents written into the page's own frames that were laid out so far.
    written_frames: usize,
    /// Read from the document the first time a form control needs them.
    labels: Option<crate::forms::Labels>,
    painting: bool,
    sheet: std::rc::Rc<scopes::Sheets>,
    style: TextStyle,
    policy: crate::csp::Policy,
    /// Flex items whose cell width already resolved their own width, min-width
    /// and max-width; walking them must not apply those percentages again.
    fill_items: Vec<ego_tree::NodeId>,
    /// Top-fixed bars (site headers) are laid out first, wherever the DOM
    /// holds them; a real browser paints them over the top of the page.
    hoisted: Vec<ego_tree::NodeId>,
    header_rows: usize,
    /// Bottom-pinned fixed elements, laid out after the rest of the page.
    sunk: Vec<(ego_tree::NodeId, crate::css::Style, usize, bool)>,
    /// The dialog to show in front of the page, laid out after everything else.
    dialog: Option<(ego_tree::NodeId, crate::css::Style, usize)>,
    floats: Vec<fragment::Float>,
    /// The list item numbered last.
    last_item: Option<(ego_tree::NodeId, i32)>,
    /// The marker of the item that starts on a row.
    item_row: Option<(usize, String)>,
    /// `text-align` of the block whose lines are being built.
    align: u8,
    overlays: Vec<fragment::Overlay>,
    /// The element that the next `walk` lays out where it stands, float or not.
    anchored: Option<ego_tree::NodeId>,
    /// Sizes of the pictures that are here already; `None` when the terminal shows none.
    pictures: Option<std::rc::Rc<Pictures>>,
    hoisting: Option<ego_tree::NodeId>,
    live: bool,
}
pub(crate) fn is_block_tag(tag: &str) -> bool {
    matches!(
        tag,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "body"
            | "details"
            | "summary"
            | "div"
            | "dl"
            | "dt"
            | "dd"
            | "fieldset"
            | "figure"
            | "figcaption"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "li"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "tr"
            | "ul"
    )
}
impl Layout {
    // Keep the whole DOM for styles, events and form state. Only a live snapshot
    // can give the user a way to reveal the body, so static pages stay readable.
    fn closed_summary<'a>(&self, node: NodeRef<'a, Node>) -> Option<NodeRef<'a, Node>> {
        let el = node.value().as_element()?;
        if !self.live || el.name() != "details" || el.attr("open").is_some() {
            return None;
        }
        let summary = node
            .children()
            .filter_map(ElementRef::wrap)
            .find(|el| el.value().name() == "summary")?;
        summary.value().attr("data-metis-node-id")?;
        Some(*summary)
    }

    // Only the first direct summary controls a disclosure.
    fn summary_open(&self, element: ElementRef<'_>) -> Option<bool> {
        if !self.live || element.value().name() != "summary" {
            return None;
        }
        let parent = ElementRef::wrap(element.parent()?)?;
        if parent.value().name() != "details"
            || element
                .prev_siblings()
                .filter_map(ElementRef::wrap)
                .any(|s| s.value().name() == "summary")
        {
            return None;
        }
        Some(parent.value().attr("open").is_some())
    }

    /// Styles are large: they live outside the stack frame of each nested element.
    #[inline(never)]
    fn own_style(
        &self,
        node: NodeRef<'_, Node>,
        inherited: &crate::css::Style,
    ) -> Box<crate::css::Style> {
        Box::new(match ElementRef::wrap(node) {
            Some(element) if !skips_layout(element) => self.element_style(element, inherited),
            _ if matches!(node.value(), Node::Text(_)) => crate::css::Style::default(),
            _ => inherited.clone(),
        })
    }
    fn element_style(
        &self,
        element: ElementRef<'_>,
        parent: &crate::css::Style,
    ) -> crate::css::Style {
        self.sheet.style_allowed(
            element,
            parent,
            self.policy.inline(
                element.value().attr("style").unwrap_or(""),
                false,
                true,
                None,
            ),
        )
    }
    // Keep media, form and action temporaries out of the recursive walk's stack frame.
    #[inline(never)]
    fn paint_element<'a>(
        &mut self,
        element: ElementRef<'a>,
        style: &crate::css::Style,
    ) -> Result<Option<(&'a str, usize)>> {
        let node = *element;
        let el = element.value();
        let tag = el.name();
        let mut action_label = None;
        if tag == "form" && !style.invisible && self.page.forms.len() < 64 {
            let labels = self
                .labels
                .get_or_insert_with(|| crate::forms::Labels::new(element));
            let mut form = crate::forms::parse_with(element, labels);
            let base = if form.action.is_empty() {
                self.page.url.as_str()
            } else {
                self.page.base_url.as_str()
            };
            form.supported &= url::Url::parse(base)
                .and_then(|u| u.join(&form.action))
                .is_ok_and(|u| self.policy.form(&u));
            let index = self.page.forms.len();
            self.page.forms.push(form);
            self.page.links.push(Link {
                target: format!("Form {}", index + 1),
                line: self.page.lines.len(),
                form: Some(index),
                node_id: None,
                click_only: false,
                download: None,
                video: None,
            });
            self.normal(&format!("[{}: open form]", self.page.links.len()))?;
            self.boundary()?;
        }
        if tag == "br" {
            self.flush()?;
        }
        // Only `display:list-item` has a marker: a flex/grid `li` (a tile, a card) has none.
        if tag == "li" && !style.no_marker && !style.flex && !style.grid {
            self.item_marker(element, style)?;
        }
        if matches!(tag, "td" | "th") && !self.line.is_empty() {
            self.normal(" | ")?;
        }
        if tag == "video" {
            if !style.invisible {
                self.video_labels += 1;
            }
            let sources = if let Some(source) = el.attr("src") {
                vec![source]
            } else {
                element
                    .children()
                    .filter_map(ElementRef::wrap)
                    .filter(|child| {
                        child.value().name() == "source"
                            && self.sheet.matches_media(child.value().attr("media"))
                            && child.value().attr("type").is_none_or(|hint| {
                                let mime = hint.split(';').next().unwrap_or("").trim();
                                mime.is_empty()
                                    || mime
                                        .get(..6)
                                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("video/"))
                                    || mime.eq_ignore_ascii_case("application/ogg")
                            })
                    })
                    .filter_map(|child| child.value().attr("src"))
                    .filter(|source| source.len() <= 8192 && !source.trim().is_empty())
                    .take(4)
                    .collect()
            };
            self.paint_video(element, sources, style)?;
        }
        if tag == "img" {
            let mut drawn = false;
            // A script shows this one when its file is here, so the file is asked for unseen.
            let awaited = self.pictures.is_some() && el.attr("data-metis-load").is_some();
            if (!style.invisible || awaited) && self.page.images.len() < 128 {
                if let Some(source) = fragment::picture_source(element) {
                    let target = safe_text(&source).replace(['\n', '\t'], "");
                    let place = if style.invisible {
                        None
                    } else {
                        self.picture(&target, alt_text(el).unwrap_or(""), style)?
                    };
                    if awaited {
                        let node = el.attr("data-metis-node-id").and_then(|id| id.parse().ok());
                        self.page
                            .awaited
                            .extend(node.map(|node| (node, target.clone())));
                    }
                    drawn = place.is_some();
                    let (line, column, width, height) =
                        place.unwrap_or((self.page.lines.len(), 0, 0, 0));
                    let ask = awaited || !drawn && self.unmeasured(&target, style);
                    self.page.images.push(Image {
                        target,
                        ask,
                        label: safe_text(el.attr("alt").unwrap_or("Image"))
                            .replace(['\n', '\t'], " ")
                            .chars()
                            .take(512)
                            .collect(),
                        line,
                        column,
                        width,
                        height,
                    });
                }
            }
            if !drawn {
                self.normal(&self.image_text(el, style))?;
            }
        }
        if self.live
            && !style.invisible
            && el.attr("inert").is_none()
            && matches!(tag, "input" | "textarea" | "select")
            && self.page.controls.len() < 128
            && el.attr("data-metis-node-id").is_some()
            && el.attr("form").is_none()
            && !(tag == "select" && el.attr("multiple").is_some())
            && !element
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(|parent| {
                    matches!(parent.value().name(), "form" | "datalist")
                        || parent.attr("inert").is_some()
                })
        {
            let labels = self
                .labels
                .get_or_insert_with(|| crate::forms::Labels::new(element));
            let field = crate::forms::parse_field(element, labels);
            if field.standalone() && field.admissible() {
                self.page.links.push(Link {
                    target: format!("Edit {}", field.kind),
                    line: self.page.lines.len(),
                    form: None,
                    node_id: field.node_id,
                    click_only: true,
                    download: None,
                    video: None,
                });
                self.normal(&format!("[{}]", self.page.links.len()))?;
                if tag == "textarea" && field.value.is_empty() {
                    // The page draws its own label; only a placeholder or name stands in here.
                    let hint = el
                        .attr("placeholder")
                        .or_else(|| el.attr("aria-label"))
                        .or_else(|| el.attr("name"))
                        .unwrap_or("textarea");
                    self.normal(&format!("[{}]", safe_text(hint).replace(['\n', '\t'], " ")))?;
                }
                self.page.controls.push(field);
            }
        }
        if matches!(tag, "input" | "select") {
            self.paint_control(node)?;
        }
        let disclosure = self.summary_open(element);
        if !style.invisible
            && (disclosure.is_some()
                || tag == "button" && el.attr("disabled").is_none()
                || scripted_control(element, style))
        {
            if let Some(id) = el.attr("data-metis-node-id").and_then(|s| s.parse().ok()) {
                let (target, marker) = match disclosure {
                    Some(true) => ("Collapse details", "- "),
                    Some(false) => ("Expand details", "+ "),
                    None => ("Button", drawn_state(element)),
                };
                self.page.links.push(Link {
                    target: target.into(),
                    line: self.page.lines.len(),
                    form: None,
                    node_id: Some(id),
                    click_only: true,
                    download: None,
                    video: None,
                });
                self.normal(&format!("[{}]{marker}", self.page.links.len()))?;
                action_label = action_label_for(element)
                    .or(disclosure.map(|_| "Details"))
                    .map(|label| (label, self.visible_glyphs));
            }
        }
        if tag == "a"
            && !style.invisible
            && !self.repeats_previous_link(node)
            && !self.icon_twin(node)
        {
            if let Some(target) = el.attr("href").filter(|s| s.len() <= 8192) {
                self.page.links.push(Link {
                    target: safe_text(target).replace(['\n', '\t'], ""),
                    line: self.page.lines.len(),
                    form: None,
                    node_id: el.attr("data-metis-node-id").and_then(|s| s.parse().ok()),
                    click_only: false,
                    download: el.attr("download").map(|name| {
                        safe_text(name)
                            .replace(['\n', '\t'], "")
                            .chars()
                            .take(160)
                            .collect()
                    }),
                    video: None,
                });
                self.normal(&format!("[{}]", self.page.links.len()))?;
                // An empty label marks "fall back to the address" when nothing else names it.
                action_label = action_label_for(element)
                    .or_else(|| {
                        (!style.positioned_outside_flow && el.attr("aria-hidden") != Some("true"))
                            .then_some("")
                    })
                    .map(|label| (label, self.visible_glyphs));
            }
        }
        Ok(action_label)
    }
    /// A player: its title, and where pictures can be drawn a box with a number to start it.
    #[inline(never)]
    fn paint_video(
        &mut self,
        element: ElementRef<'_>,
        sources: Vec<&str>,
        style: &crate::css::Style,
    ) -> Result<()> {
        let el = element.value();
        let title = el.attr("title").filter(|text| !text.trim().is_empty());
        let label: String = safe_text(
            el.attr("title")
                .or_else(|| el.attr("aria-label"))
                .unwrap_or("Video"),
        )
        .replace(['\n', '\t'], " ")
        .chars()
        .take(512)
        .collect();
        let sources: Vec<String> = sources
            .into_iter()
            .filter(|source| !source.trim().is_empty() && source.len() <= 8192)
            .take(32usize.saturating_sub(self.page.videos.len()))
            .map(|source| safe_text(source).replace(['\n', '\t'], ""))
            .collect();
        let sources = if style.invisible { Vec::new() } else { sources };
        let mut place = None;
        if self.pictures.is_some() && !sources.is_empty() {
            self.page.links.push(Link {
                target: "Play video".into(),
                line: self.page.lines.len(),
                form: None,
                node_id: None,
                click_only: true,
                download: None,
                video: Some(self.page.videos.len()),
            });
            self.normal(&format!("[{}]", self.page.links.len()))?;
            let mut style = style.clone();
            style.picture.ratio.get_or_insert(16.0 / 9.0);
            if style.picture.width.flatten().is_none() && style.picture.height.flatten().is_none() {
                style.picture.width = Some(Some(crate::css::Length::Cells(32)));
            }
            let poster = el
                .attr("poster")
                .filter(|poster| !poster.trim().is_empty() && poster.len() <= 131072)
                .map(|poster| safe_text(poster).replace(['\n', '\t'], ""));
            // The player keeps its own proportions whatever the poster has.
            place = self.picture("", &format!("▶ {}", title.unwrap_or("Video")), &style)?;
            if let (Some(target), Some((line, column, width, height)), true) =
                (poster, place, self.page.images.len() < 128)
            {
                self.page.images.push(Image {
                    target,
                    ask: false,
                    label: label.clone(),
                    line,
                    column,
                    width,
                    // The controls have the last row.
                    height: height.saturating_sub(1).max(1),
                });
            }
        }
        for target in sources {
            let (line, column, width, height) = place.unwrap_or((self.page.lines.len(), 0, 0, 0));
            self.page.videos.push(Video {
                target,
                label: label.clone(),
                line,
                column,
                width,
                height,
            });
        }
        if place.is_none() {
            self.normal(title.unwrap_or("[video]"))?;
        }
        Ok(())
    }
    /// The toggle already shows its name beside its number; its label would
    /// repeat it some rows away. Pages often hide the checkbox and draw only the
    /// label, which is then the one place the name appears.
    fn repeats_menu_name(&self, label: ElementRef<'_>, inherited: &crate::css::Style) -> bool {
        toggle_named_by(label).is_some_and(|toggle| {
            let style = self.element_style(toggle, inherited);
            !style.hidden
                && !style.invisible
                && !(self.page.reader && (reader::secondary(toggle) || style.fixed))
        })
    }
    /// A frame's own document is not loaded into the page. It becomes a link that opens the
    /// document as a page of its own; one written into the page (`srcdoc`) shows its text.
    #[inline(never)]
    fn frame(&mut self, element: ElementRef<'_>, inherited: &crate::css::Style) -> Result<()> {
        let el = element.value();
        let style = self.element_style(element, inherited);
        // Pages use hidden and one-pixel frames for messaging and measurement.
        let tiny = |name: &str| {
            el.attr(name)
                .and_then(|size| size.trim().trim_end_matches("px").parse::<u32>().ok())
                .is_some_and(|size| size < 10)
        };
        if style.hidden
            || style.invisible
            || style.positioned_outside_flow
            || style.height == Some(0)
            || tiny("width")
            || tiny("height")
            || el.attr("aria-hidden") == Some("true")
            || (self.page.reader && reader::secondary(element))
        {
            return Ok(());
        }
        if let Some(html) = el.attr("srcdoc") {
            return self.written_frame(html);
        }
        let Some(target) = el
            .attr("src")
            .filter(|source| !source.trim().is_empty() && source.len() <= 8192)
            .and_then(|source| url::Url::parse(&self.page.base_url).ok()?.join(source).ok())
            .filter(|url| {
                matches!(url.scheme(), "http" | "https")
                    && url.as_str().len() <= 8192
                    && self.policy.frame(url)
            })
        else {
            return Ok(());
        };
        let name = [el.attr("title"), el.attr("aria-label")]
            .into_iter()
            .flatten()
            .map(|text| {
                safe_text(text)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .find(|text| !text.is_empty())
            .map(|text| text.chars().take(80).collect::<String>() + " · ")
            .unwrap_or_default();
        self.boundary()?;
        self.page.links.push(Link {
            target: target.to_string(),
            line: self.page.lines.len(),
            form: None,
            node_id: None,
            click_only: false,
            download: None,
            video: None,
        });
        self.normal(&format!(
            "[{}]Open frame: {name}{}",
            self.page.links.len(),
            safe_text(target.host_str().unwrap_or_default())
        ))?;
        self.boundary()
    }
    fn written_frame(&mut self, html: &str) -> Result<()> {
        const BYTES: usize = 65_536;
        const LINES: usize = 200;
        if html.len() > BYTES || self.written_frames >= 4 || INSIDE_FRAME.replace(true) {
            return Ok(());
        }
        self.written_frames += 1;
        let page = document::render_with_policy(
            html.as_bytes(),
            self.width,
            &Default::default(),
            &self.page.url,
            &self.page.policies,
        );
        INSIDE_FRAME.set(false);
        // A frame that cannot be laid out must not take the page with it.
        let Ok(mut page) = page else { return Ok(()) };
        // Its links and forms are not wired up, so their numbers would mislead.
        for (index, link) in page.links.iter().enumerate() {
            if let Some(line) = page.lines.get_mut(link.line) {
                for marker in [
                    format!("[{}]", index + 1),
                    format!("[{}: open form]", index + 1),
                ] {
                    *line = line.replacen(&marker, "", 1);
                }
            }
        }
        self.boundary()?;
        for line in page.lines.iter().take(LINES) {
            self.normal(line)?;
            self.boundary()?;
        }
        Ok(())
    }
    fn walk(
        &mut self,
        node: NodeRef<'_, Node>,
        depth: usize,
        inherited: &crate::css::Style,
    ) -> Result<()> {
        if self.text_cache.is_some() && self.try_block(node, depth, inherited)? {
            return Ok(());
        }
        self.visited += 1;
        if depth > 256 || self.visited > MAX_NODES {
            bail!("DOM complexity limit exceeded");
        }
        let mut block = false;
        let previous_videos = self.video_labels;
        let mut marker_joined = false;
        let old_left = self.left;
        let old_width = self.width;
        let old_align = self.align;
        let mut content_start = 0;
        let mut background = None;
        let mut border = None;
        let mut padding = [0usize; 4];
        let mut border_cells = [0usize; 4];
        let mut style = self.own_style(node, inherited);
        let mut action_label = None;
        let mut terminal_icon_action = false;
        let mut heading = None;
        let mut main_start = None;
        let first_float = self.floats.len();
        match node.value() {
            Node::Text(t) => {
                self.paint_text(node.id(), t, inherited)?;
                return Ok(());
            }
            Node::Element(el) => {
                let tag = el.name();
                let element = ElementRef::wrap(node).expect("element node");
                let anchored = self.anchored.take() == Some(node.id());
                if tag == "iframe" {
                    return self.frame(element, inherited);
                }
                if skips_layout(element) || self.repeats_menu_name(element, inherited) {
                    return Ok(());
                }
                if self.hoisted.contains(&node.id()) && self.hoisting != Some(node.id()) {
                    return Ok(());
                }
                if self.page.reader {
                    if reader::secondary(element) || style.fixed {
                        return Ok(());
                    }
                    reader::style(&mut style, tag);
                }
                if tag == "hr" {
                    Self::rule(&mut style);
                }
                self.set_paint(&style);
                if tag == "html" {
                    self.page.canvas = self.style.clone();
                } else if tag == "body" {
                    // The root's background paints the canvas; the body only
                    // supplies one when the root has none (CSS 2.1 §14.2).
                    let root_background = self.page.canvas.background.clone();
                    self.page.canvas = self.style.clone();
                    if root_background.is_some() {
                        self.page.canvas.background = root_background;
                    }
                }
                if style.hidden {
                    return Ok(());
                }
                // Without an actionable summary, keep ordinary answers readable
                // but do not print every floating menu on the page.
                if style.positioned_outside_flow
                    && tag != "summary"
                    && node
                        .parent()
                        .and_then(ElementRef::wrap)
                        .is_some_and(|parent| {
                            parent.value().name() == "details"
                                && parent.value().attr("open").is_none()
                        })
                {
                    return Ok(());
                }
                if !anchored
                    && (style.positioned_outside_flow
                        && self.popover(element, &style, inherited, depth)?
                        || style.float_side != 0
                            && !style.positioned_outside_flow
                            && self.float(element, &style, inherited, depth)?)
                {
                    return Ok(());
                }
                if style.clear != 0 {
                    self.clear_sides(style.clear)?;
                }
                main_start = self.main_start(el);
                block = is_block_tag(tag);
                block |=
                    matches!(tag, "td" | "th") && style.borders.iter().any(|side| side.cells() > 0);
                block = style.block.unwrap_or(block);
                if block {
                    // A block that opens right after a bare link marker (`<a><div>Label`)
                    // continues that row instead of starting a new one.
                    let joins_marker = self.marker_only_line() && style.borders[0].cells() == 0;
                    marker_joined = joins_marker;
                    if joins_marker {
                        // Its top gutter would push the marker away from the label.
                        style.margin[0] = 0;
                        style.padding[0] = 0;
                        self.space = self.line.ends_with(['+', '-']);
                    } else {
                        self.boundary()?;
                        self.blank(style.margin[0])?;
                    }
                    // Pictures in the line before belong to that line.
                    self.clear_own(0, false)?;
                    let (mut base_left, mut base_width) = (old_left, old_width);
                    if !self.floats.is_empty()
                        && (style.flex
                            || style.grid
                            || style.contains_floats
                            || tag == "table"
                            || style.background != inherited.background
                            || style.borders.iter().any(|side| side.cells() > 0))
                    {
                        (base_left, base_width) = self.room_beside_floats()?;
                        self.left = base_left;
                        self.width = base_width;
                    }
                    let available = base_width.saturating_sub(base_left).max(1);
                    self.align = style.text_align;
                    border_cells = std::array::from_fn(|side| style.borders[side].cells());
                    border_cells[3] = border_cells[3].min(available.saturating_sub(1));
                    border_cells[1] =
                        border_cells[1].min(available.saturating_sub(border_cells[3] + 1));
                    let mut remaining = available - border_cells[3] - border_cells[1];
                    let margin_left = style.margin[3].min(remaining.saturating_sub(1));
                    remaining -= margin_left;
                    padding = style.padding;
                    if tag == "body" {
                        // A top bar already occupies real rows in the terminal. Count
                        // them against the space the page reserved underneath it.
                        padding[0] = padding[0].saturating_sub(self.header_rows);
                    }
                    padding[3] = padding[3].min(remaining.saturating_sub(1));
                    remaining -= padding[3];
                    let margin_right = style.margin[1].min(remaining.saturating_sub(1));
                    remaining -= margin_right;
                    padding[1] = padding[1].min(remaining.saturating_sub(1));
                    let content = remaining - padding[1];
                    let horizontal_edges =
                        border_cells[1] + border_cells[3] + padding[1] + padding[3];
                    let resolve_width = |length: crate::css::Length| {
                        let width = length.resolve(available);
                        if style.border_box {
                            width.saturating_sub(horizontal_edges)
                        } else {
                            width
                        }
                    };
                    let fill = self.fill_items.contains(&node.id());
                    // `width:0` on a box with content (a slider script that measured 0 and wrote
                    // `width:0px`) is auto here: a browser lets the text overflow, a terminal cannot.
                    let mut width = if fill {
                        content
                    } else {
                        style
                            .width
                            .filter(|w| w.resolve(available) > 0)
                            .map(resolve_width)
                            .unwrap_or(content)
                    };
                    if !fill {
                        if let Some(max) = style.max_width {
                            width = width.min(resolve_width(max));
                        }
                        if let Some(min) = style.min_width {
                            width = width.max(resolve_width(min));
                        }
                    }
                    // An icon's CSS width can be smaller than the terminal's
                    // numbered text action. Fit the fallback in the available track.
                    let numbered_action = !style.invisible
                        && match tag {
                            "a" => el.attr("href").is_some_and(|href| href.len() <= 8192),
                            "summary" => self.summary_open(element).is_some(),
                            "button" => {
                                el.attr("disabled").is_none()
                                    && el.attr("data-metis-node-id").is_some()
                            }
                            _ => false,
                        };
                    let label = numbered_action
                        .then(|| action_label_for(element))
                        .flatten()
                        .filter(|_| crate::html_tree::text(element).trim().is_empty());
                    if let Some(label) = label {
                        terminal_icon_action = true;
                        let label = safe_text(&label.chars().take(160).collect::<String>());
                        let marker = format!("[{}] ", self.page.links.len() + 1);
                        width = width.max(UnicodeWidthStr::width(label.as_str()) + marker.len());
                    }
                    width = self.word_floor(element, &style, depth, width);
                    if matches!(tag, "img" | "video") {
                        width = self
                            .picture_width(element, &style, content)
                            .unwrap_or(width);
                    }
                    let width = width.clamp(1, content);
                    let spare = content - width;
                    let auto_left = if style.auto_margin_left {
                        spare / if style.auto_margin_right { 2 } else { 1 }
                    } else {
                        0
                    };
                    self.left = base_left + margin_left + auto_left + border_cells[3] + padding[3];
                    self.width = self.left + width;
                    let box_column = self.left - padding[3] - border_cells[3];
                    let box_right = self.width + padding[1] + border_cells[1];
                    if !style.invisible && border_cells.iter().any(|width| *width > 0) {
                        if self.page.borders.len() >= 10_000 {
                            bail!("Border complexity limit exceeded");
                        }
                        let mut sides = style.borders.clone();
                        for (index, side) in sides.iter_mut().enumerate() {
                            side.width = border_cells[index];
                            if side.color.is_none() {
                                side.color = style.color.clone();
                            }
                        }
                        border = Some(self.page.borders.len());
                        self.page.borders.push(Border {
                            line: self.page.lines.len(),
                            column: box_column,
                            width: box_right - box_column,
                            height: 0,
                            sides,
                        });
                    }
                    if let Some((r, g, b)) = style
                        .background
                        .as_deref()
                        .filter(|_| !style.invisible)
                        .and_then(crate::colors::rgb)
                    {
                        if self.page.backgrounds.len() >= 10_000 {
                            bail!("Background complexity limit exceeded");
                        }
                        let column = box_column;
                        let right = box_right;
                        if right > column {
                            background = Some(self.page.backgrounds.len());
                            self.page.backgrounds.push(Background {
                                line: self.page.lines.len(),
                                column,
                                width: right - column,
                                height: 0,
                                color: format!("#{r:02x}{g:02x}{b:02x}"),
                            });
                        }
                    }
                    for _ in 0..border_cells[0] + padding[0] {
                        self.flush()?;
                    }
                    content_start = self.page.lines.len();
                }

                if (matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
                    || el
                        .attr("role")
                        .is_some_and(|role| role.eq_ignore_ascii_case("heading")))
                    && !matches!(el.attr("role"), Some("presentation" | "none"))
                    && el.attr("aria-hidden") != Some("true")
                {
                    heading = Some((self.page.lines.len(), self.visible_glyphs));
                }
                // A horizontal margin separates an inline element from its
                // neighbour; without it "Issues" and its counter read as one word.
                self.space |= style.margin[3] > 0 || !block && action_padding(node, &style, 3);
                action_label = self.paint_element(element, &style)?;
            }
            _ => {}
        }
        let name = ElementRef::wrap(node).map_or("", |e| e.value().name());
        let table = name == "table";
        let element = ElementRef::wrap(node);
        if let Some(element) = element {
            self.paint_generated(element, &style, false)?;
        }
        if let Some(summary) = self.closed_summary(node) {
            self.walk(summary, depth + 1, &style)?;
        } else if element.map_or(Ok(false), |el| self.paint_whole(el, &style))? {
            // Its children are painted too.
        } else if name != "select"
            && !(table && self.table(node, &style, depth + 1)?
                || !table
                    && !self.page.reader
                    && !terminal_icon_action
                    && self.grid(node, &style, depth + 1)?)
        {
            for child in node.children() {
                self.walk(child, depth + 1, &style)?;
            }
        }
        if let Some(element) = element {
            self.paint_generated(element, &style, true)?;
        }
        if let Some((label, _)) = action_label.filter(|(_, glyphs)| *glyphs == self.visible_glyphs)
        {
            let label = safe_text(&painted_label(label, node));
            if !label.trim().is_empty() {
                self.set_paint(&style);
                self.action_text(&label)?;
            }
        }
        if matches!(node.value(), Node::Element(_)) {
            self.space |= style.margin[1] > 0 || !block && action_padding(node, &style, 1);
        }
        if let Some((start, _)) = heading.filter(|(_, before)| *before != self.visible_glyphs) {
            // Descendant padding may precede the first word. Inline headings
            // can still be in the line being built.
            if let Some(row) =
                (start..self.page.lines.len()).find(|&i| !self.page.lines[i].trim().is_empty())
            {
                self.page.headings.push(row);
            } else if !self.line.trim().is_empty() {
                self.page.headings.push(self.page.lines.len());
            }
        }
        if let Some(start) = main_start {
            self.close_main(start);
        }
        if block && self.floats.len() > first_float {
            let whole = style.contains_floats || border.is_some() || background.is_some();
            self.clear_own(first_float, whole)?;
        }
        if block {
            // A block that joined a link marker but printed nothing (an empty image wrapper)
            // leaves the marker for the next block to join instead of stranding it on a row.
            if !(marker_joined && self.marker_only_line()) {
                self.boundary()?;
            }
            if let Some(mut height) = style.height {
                if style.border_box {
                    height = height.saturating_sub(
                        padding[0] + padding[2] + border_cells[0] + border_cells[2],
                    );
                }
                let used = self.page.lines.len().saturating_sub(content_start);
                // A player commonly reserves a pixel rectangle on an outer
                // wrapper. The terminal already painted its label and controls.
                // Discard only excess height, before positioning backgrounds,
                // borders and links. Keep intentional short gaps and text boxes.
                let video_space =
                    self.video_labels != previous_videos && height.saturating_sub(used) > 4;
                // Pages size one-line rows and controls in pixels (a 40px
                // file row) and flex-centre the text in them. A terminal row
                // is already that line; padding it only doubles the list. Empty
                // spacers and boxes with a painted edge or fill keep their size.
                let one_line_box = style.flex
                    && style.align_items == crate::css::Align::Center
                    && used == 1
                    && height <= 3
                    && border.is_none()
                    && background.is_none();
                if !video_space && !one_line_box {
                    for _ in used..height {
                        self.flush()?;
                    }
                }
            }
            for _ in 0..padding[2] + border_cells[2] {
                self.flush()?;
            }
            if let Some(index) = border {
                let paint = &mut self.page.borders[index];
                paint.height = self.page.lines.len().saturating_sub(paint.line);
                if paint.height == 0 {
                    self.page.borders.remove(index);
                }
            }
            if let Some(index) = background {
                let paint = &mut self.page.backgrounds[index];
                paint.height = self.page.lines.len().saturating_sub(paint.line);
                if paint.height == 0 {
                    self.page.backgrounds.remove(index);
                }
            }
            self.left = old_left;
            self.width = old_width;
            self.align = old_align;
            if !(marker_joined && self.marker_only_line()) {
                self.blank(style.margin[2])?;
            }
        }
        Ok(())
    }
}
/// Padding keeps two buttons apart on a screen. In running text (code before a full stop) it does
/// not separate words.
fn action_padding(node: NodeRef<'_, Node>, style: &crate::css::Style, side: usize) -> bool {
    match ElementRef::wrap(node).map_or("", |element| element.value().name()) {
        "button" => true,
        "a" => style.padding[side] > 0,
        _ => false,
    }
}
/// What stands for a picture too small or too nameless to describe.
pub(super) const ICON_MARK: &str = "▪";
/// The alt text of a picture, with the name of an icon file read as the mark of an unnamed one:
/// a single word such as "icon", "icon-search" or "header_icon_location" tells a reader nothing.
pub(super) fn alt_text(element: &scraper::node::Element) -> Option<&str> {
    let alt = element.attr("alt")?;
    let name = alt.trim();
    let asset = !name.contains(char::is_whitespace)
        && (name.split(['-', '_'])).any(|part| part.eq_ignore_ascii_case("icon"));
    Some(if asset { ICON_MARK } else { alt })
}
/// What an image paints in a terminal: its alt text, or a placeholder. A small image with no alt
/// text (a logo, spacer or tracking pixel) gets one cell instead of "[image]", which would otherwise
/// widen it into a bordered box several times its own size.
fn image_label<'a>(element: &'a scraper::node::Element, style: &crate::css::Style) -> &'a str {
    if let Some(alt) = alt_text(element) {
        return alt;
    }
    if matches!(style.width, Some(crate::css::Length::Cells(n)) if n <= 4) {
        "▪"
    } else {
        "[image]"
    }
}
