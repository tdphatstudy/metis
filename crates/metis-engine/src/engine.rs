//! Terminal layout owned by Metis. HTML parsing is delegated to html5ever via scraper.
mod flex;
mod grid;
mod incremental;
mod links;
mod postprocess;
mod reader;
use postprocess::{
    action_marker, compact_blank_runs, drop_invisible_text_colors, join_stranded_markers,
};
mod scopes;
mod sizing;
mod table;
use table::Cells;
#[cfg(test)]
mod tests;
mod text;
use anyhow::{bail, Result};
use ego_tree::NodeRef;
use scraper::{node::Node, ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub const MAX_INPUT: usize = crate::limits::ResourceMode::Standard.page_bytes_ceiling();
pub const MAX_OUTPUT: usize = 8_000_000;
pub const MAX_NODES: usize = 50_000;
pub const MAX_LINES: usize = 30_000;
/// Rows at the end of a page that may be drawn pinned to the bottom of the screen.
pub const MAX_DOCK_ROWS: usize = 8;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Page {
    pub version: u32,
    pub title: String,
    pub lines: Vec<String>,
    /// Sorted, unique rendered rows with a visible HTML or ARIA heading.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headings: Vec<usize>,
    /// This page is a reflow of a visible main or article landmark.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reader: bool,
    pub links: Vec<Link>,
    pub warnings: Vec<String>,
    pub runs: Vec<TextRun>,
    pub resources: Vec<Resource>,
    pub url: String,
    pub forms: Vec<crate::forms::Form>,
    /// Script-driven controls outside forms. They dispatch events but never submit HTTP.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<crate::forms::Field>,
    pub csp: bool,
    pub policies: Vec<String>,
    pub base_url: String,
    pub has_timers: bool,
    #[serde(default)]
    pub canvas: TextStyle,
    #[serde(default)]
    pub images: Vec<Image>,
    #[serde(default)]
    pub backgrounds: Vec<Background>,
    #[serde(default)]
    pub videos: Vec<Video>,
    #[serde(default)]
    pub borders: Vec<Border>,
    /// Link entry of the control a page script focused while handling a user action.
    #[serde(default)]
    pub focus: Option<usize>,
    /// First row of a few rows at the end of the page that a browser would pin to the corner of
    /// the viewport (a chat launcher fixed bottom-right): the terminal draws them at the bottom of
    /// the screen, whatever the scroll position. `None` when nothing is pinned.
    #[serde(default)]
    pub dock: Option<usize>,
}
impl Page {
    /// The link entry that opens or activates a DOM node, directly or through its form.
    pub fn link_for_node(&self, node: usize) -> Option<usize> {
        self.links.iter().position(|link| {
            link.node_id == Some(node)
                || link
                    .form
                    .and_then(|form| self.forms.get(form))
                    .is_some_and(|form| form.fields.iter().any(|f| f.node_id == Some(node)))
        })
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Border {
    pub line: usize,
    pub column: usize,
    pub width: usize,
    pub height: usize,
    pub sides: [crate::css::BorderSide; 4],
}
impl Border {
    fn paint_cells(&self) -> Option<usize> {
        let rows = self.sides[0].cells().checked_add(self.sides[2].cells())?;
        let columns = self.sides[1].cells().checked_add(self.sides[3].cells())?;
        self.width
            .checked_mul(rows)?
            .checked_add(self.height.checked_sub(rows)?.checked_mul(columns)?)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Background {
    pub line: usize,
    pub column: usize,
    pub width: usize,
    pub height: usize,
    pub color: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Video {
    pub target: String,
    pub label: String,
    pub line: usize,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Image {
    pub target: String,
    pub label: String,
    pub line: usize,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    pub target: String,
    pub script: bool,
    pub nonce: Option<String>,
    pub integrity: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub use_credentials: bool,
    /// Module scripts and explicit `crossorigin` loads require an origin grant.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cors: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    pub target: String,
    pub line: usize,
    pub form: Option<usize>,
    pub node_id: Option<usize>,
    pub click_only: bool,
    #[serde(default)]
    pub download: Option<String>,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub color: Option<String>,
    pub background: Option<String>,
    pub bold: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextRun {
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub style: TextStyle,
}
impl Page {
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
    /// A worker is untrusted even when its JSON is syntactically valid.
    pub fn validate(&self) -> Result<()> {
        if self.dock.is_some_and(|start| start >= self.lines.len()) {
            bail!("Invalid dock row");
        }
        if self.borders.len() > 10_000
            || self.borders.iter().any(|border| {
                border.height == 0
                    || border.width == 0
                    || border.line >= self.lines.len()
                    || border.height > self.lines.len() - border.line
                    || border.column >= MAX_OUTPUT
                    || border.width > MAX_OUTPUT - border.column
                    || border.sides.iter().any(|side| {
                        side.width > 3
                            || side.color.as_ref().is_some_and(|color| {
                                color.len() > 64
                                    || unsafe_text(color)
                                    || (color != "transparent"
                                        && crate::colors::rgb(color).is_none())
                            })
                    })
                    || border.sides[1].cells() + border.sides[3].cells() >= border.width
                    || border.sides[0].cells() + border.sides[2].cells() > border.height
                    || border.sides.iter().all(|side| side.cells() == 0)
            })
        {
            bail!("Invalid border rectangle");
        }
        if self
            .borders
            .iter()
            .try_fold(0usize, |total, border| {
                total.checked_add(border.paint_cells()?)
            })
            .is_none_or(|cells| cells > MAX_OUTPUT)
        {
            bail!("Border paint complexity limit exceeded");
        }
        if self.backgrounds.len() > 10_000
            || self.backgrounds.iter().any(|paint| {
                paint.height == 0
                    || paint.width == 0
                    || paint.line >= self.lines.len()
                    || paint.column >= MAX_OUTPUT
                    || paint.width > MAX_OUTPUT - paint.column
                    || paint.height > self.lines.len() - paint.line
                    || paint.color.len() > 64
                    || unsafe_text(&paint.color)
                    || crate::colors::rgb(&paint.color).is_none()
            })
        {
            bail!("Invalid background rectangle");
        }
        if self.videos.len() > 32
            || self.videos.iter().any(|video| {
                video.target.len() > 8192
                    || unsafe_text(&video.target)
                    || video.label.len() > 4096
                    || unsafe_text(&video.label)
                    || video.line >= self.lines.len()
            })
        {
            bail!("Invalid video references");
        }
        if self.images.len() > 128
            || self.images.iter().any(|image| {
                image.target.len() > 131072
                    || unsafe_text(&image.target)
                    || image.label.len() > 4096
                    || unsafe_text(&image.label)
                    || image.line >= self.lines.len()
            })
        {
            bail!("Invalid image references");
        }
        if [&self.canvas.color, &self.canvas.background]
            .into_iter()
            .flatten()
            .any(|s| s.len() > 64 || unsafe_text(s))
        {
            bail!("Invalid canvas style");
        }
        if self.policies.len() > 32
            || self
                .policies
                .iter()
                .any(|s| s.len() > 8192 || unsafe_text(s))
            || self.base_url.len() > 8192
            || unsafe_text(&self.base_url)
        {
            bail!("Invalid document policy metadata");
        }
        if self.resources.iter().any(|r| {
            r.integrity
                .as_ref()
                .is_some_and(|s| s.len() > 8192 || unsafe_text(s))
        }) {
            bail!("Invalid resource integrity metadata");
        }
        if self.resources.len() > 32
            || self.resources.iter().any(|r| {
                r.target.len() > 8192
                    || unsafe_text(&r.target)
                    || r.nonce
                        .as_ref()
                        .is_some_and(|s| s.len() > 8192 || unsafe_text(s))
            })
            || self.url.len() > 8192
            || unsafe_text(&self.url)
        {
            bail!("Invalid resource metadata");
        }
        if self.headings.len() > self.lines.len()
            || self.headings.windows(2).any(|pair| pair[0] >= pair[1])
            || self.headings.iter().any(|&row| {
                self.lines
                    .get(row)
                    .is_none_or(|line| line.trim().is_empty())
            })
        {
            bail!("Invalid heading rows");
        }
        if self.version != 1 || self.lines.len() > MAX_LINES || self.links.len() > MAX_NODES {
            bail!("Invalid renderer response");
        }
        if self
            .lines
            .iter()
            .any(|s| s.len() > MAX_OUTPUT || unsafe_text(s))
            || unsafe_text(&self.title)
            || self.title.len() > 4096
            || self.warnings.iter().any(|s| unsafe_text(s))
            || self.links.iter().any(|l| {
                l.node_id.is_some_and(|id| id > MAX_NODES)
                    || l.line >= self.lines.len()
                    || l.target.len() > 8192
                    || unsafe_text(&l.target)
                    || l.download
                        .as_ref()
                        .is_some_and(|name| name.len() > 1024 || unsafe_text(name))
            })
        {
            bail!("Unsafe renderer response");
        }
        if self.runs.len() > 100_000 {
            bail!("Too many style runs");
        }
        if self.forms.len() > 64
            || self
                .links
                .iter()
                .any(|l| l.form.is_some_and(|i| i >= self.forms.len()))
        {
            bail!("Invalid form metadata");
        }
        for form in &self.forms {
            if form.node_id.is_some_and(|id| id > MAX_NODES)
                || form.action.len() > 8192
                || unsafe_text(&form.action)
                || form.method.len() > 16
                || unsafe_text(&form.method)
                || form.fields.len() > 256
            {
                bail!("Invalid form");
            }
        }
        if self.controls.len() > 128
            || self.controls.iter().any(|field| {
                !field.standalone()
                    || !self.links.iter().any(|link| {
                        link.click_only && link.form.is_none() && link.node_id == field.node_id
                    })
            })
        {
            bail!("Invalid standalone control");
        }
        for field in self
            .forms
            .iter()
            .flat_map(|form| &form.fields)
            .chain(&self.controls)
        {
            if field.node_id.is_some_and(|id| id > MAX_NODES) {
                bail!("Invalid field target");
            }
            for value in [&field.name, &field.label, &field.kind, &field.value] {
                if value.len() > 65_536
                    || value
                        .chars()
                        .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
                {
                    bail!("Invalid form field");
                }
            }
            if field.options.len() > 256
                || field.options.iter().any(|(v, l)| {
                    v.len() > 8192 || l.len() > 8192 || unsafe_text(v) || unsafe_text(l)
                })
            {
                bail!("Invalid select options");
            }
        }
        let mut previous = (0, 0);
        for run in &self.runs {
            let Some(line) = self.lines.get(run.line) else {
                bail!("Invalid style line");
            };
            if run.start >= run.end
                || run.end > line.len()
                || !line.is_char_boundary(run.start)
                || !line.is_char_boundary(run.end)
                || (run.line, run.start) < previous
                || run
                    .style
                    .color
                    .as_ref()
                    .is_some_and(|s| s.len() > 64 || unsafe_text(s))
                || run
                    .style
                    .background
                    .as_ref()
                    .is_some_and(|s| s.len() > 64 || unsafe_text(s))
            {
                bail!("Invalid style range");
            }
            previous = (run.line, run.end);
        }
        Ok(())
    }
}
fn unsafe_text(s: &str) -> bool {
    s.chars().any(|c| c.is_control())
}
pub fn safe_text(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect()
}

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
    matches!(
        element.value().name(),
        "head" | "script" | "style" | "template" | "iframe" | "noscript"
    )
}

fn action_label_for(element: ElementRef<'_>) -> Option<&str> {
    element
        .value()
        .attr("aria-label")
        .filter(|label| !label.trim().is_empty())
        .or_else(|| element.value().attr("title"))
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
    /// Lays out top-fixed elements ahead of the document and records them so
    /// the main walk skips them.
    fn hoist_top_fixed(&mut self, document: &Html) -> Result<()> {
        let mut found: Vec<(ego_tree::NodeId, crate::css::Style, usize)> = Vec::new();
        let mut sunk: Vec<(ego_tree::NodeId, crate::css::Style, usize, bool)> = Vec::new();
        let mut stack = vec![(document.tree.root(), crate::css::Style::default(), 0usize)];
        while let Some((node, parent, depth)) = stack.pop() {
            let mut next = Vec::new();
            let summary = self.closed_summary(node);
            for child in node.children() {
                // Fixed descendants must not escape a closed disclosure during the prepass.
                if summary.is_some_and(|shown| shown.id() != child.id()) {
                    continue;
                }
                let Some(element) = ElementRef::wrap(child) else {
                    continue;
                };
                if skips_layout(element) || depth > 64 {
                    continue;
                }
                let style = self.sheet.style_allowed(
                    element,
                    &parent,
                    self.policy.inline(
                        element.value().attr("style").unwrap_or(""),
                        false,
                        true,
                        None,
                    ),
                );
                if style.hidden {
                    continue;
                }
                if crate::css::Sheet::pins_to_top(&style) {
                    if found.len() < 4 {
                        found.push((child.id(), parent.clone(), depth));
                    }
                } else if style.fixed && style.has_bottom && !style.has_top {
                    // Pinned to the bottom of the viewport: it belongs after the content, wherever
                    // the page's markup puts it (a cookie banner is often the first child of body).
                    if sunk.len() < 4 {
                        // A short control at the right edge stays pinned (the dock); the rest
                        // (cookie banners) is simply the end of the page.
                        let pinned =
                            style.has_right && !style.has_left && crate::css::is_launcher(element);
                        sunk.push((child.id(), parent.clone(), depth, pinned));
                    }
                } else {
                    next.push((child, style, depth + 1));
                }
            }
            // Pop siblings in document order so hoisted bars keep it too.
            stack.extend(next.into_iter().rev());
        }
        self.hoisted = found
            .iter()
            .map(|(id, _, _)| *id)
            .chain(sunk.iter().map(|(id, _, _, _)| *id))
            .collect();
        self.sunk = sunk;
        for (id, parent, depth) in found {
            if let Some(node) = document.tree.get(id) {
                self.hoisting = Some(id);
                self.walk(node, depth, &parent)?;
                self.hoisting = None;
            }
        }
        Ok(())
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
            let mut form = crate::forms::parse(element);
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
            });
            self.normal(&format!("[{}: open form]", self.page.links.len()))?;
            self.boundary()?;
        }
        if tag == "br" {
            self.flush()?;
        }
        // Only `display:list-item` has a marker: a flex/grid `li` (a tile, a card) has none.
        if tag == "li" && !style.no_marker && !style.flex && !style.grid {
            self.normal("• ")?;
        }
        if matches!(tag, "td" | "th") && !self.line.is_empty() {
            self.normal(" | ")?;
        }
        if tag == "video" {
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
            for source in sources {
                if style.invisible || self.page.videos.len() >= 32 {
                    break;
                }
                if !source.trim().is_empty() && source.len() <= 8192 {
                    self.page.videos.push(Video {
                        target: safe_text(source).replace(['\n', '\t'], ""),
                        label: safe_text(
                            el.attr("title")
                                .or_else(|| el.attr("aria-label"))
                                .unwrap_or("Video"),
                        )
                        .replace(['\n', '\t'], " ")
                        .chars()
                        .take(512)
                        .collect(),
                        line: self.page.lines.len(),
                    });
                }
            }
            self.normal(
                el.attr("title")
                    .filter(|text| !text.trim().is_empty())
                    .unwrap_or("[video]"),
            )?;
        }
        if tag == "img" {
            if !style.invisible && self.page.images.len() < 128 {
                if let Some(source) = el.attr("src").filter(|s| s.len() <= 131072) {
                    self.page.images.push(Image {
                        target: safe_text(source).replace(['\n', '\t'], ""),
                        label: safe_text(el.attr("alt").unwrap_or("Image"))
                            .replace(['\n', '\t'], " ")
                            .chars()
                            .take(512)
                            .collect(),
                        line: self.page.lines.len(),
                    });
                }
            }
            self.normal(&self.image_text(el, style))?;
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
            let field = crate::forms::parse_field(element);
            if field.standalone() {
                self.page.links.push(Link {
                    target: format!("Edit {}", field.kind),
                    line: self.page.lines.len(),
                    form: None,
                    node_id: field.node_id,
                    click_only: true,
                    download: None,
                });
                self.normal(&format!("[{}]", self.page.links.len()))?;
                if tag == "textarea" && field.value.is_empty() {
                    self.normal(&format!("[{}]", field.label))?;
                }
                self.page.controls.push(field);
            }
        }
        if matches!(tag, "input" | "select") {
            self.paint_control(node)?;
        }
        let disclosure = self.summary_open(element);
        if !style.invisible
            && (disclosure.is_some() || tag == "button" && el.attr("disabled").is_none())
        {
            if let Some(id) = el.attr("data-metis-node-id").and_then(|s| s.parse().ok()) {
                let (target, marker) = match disclosure {
                    Some(true) => ("Collapse details", "- "),
                    Some(false) => ("Expand details", "+ "),
                    None => ("Button", ""),
                };
                self.page.links.push(Link {
                    target: target.into(),
                    line: self.page.lines.len(),
                    form: None,
                    node_id: Some(id),
                    click_only: true,
                    download: None,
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
        let mut marker_joined = false;
        let old_left = self.left;
        let old_width = self.width;
        let mut content_start = 0;
        let mut background = None;
        let mut border = None;
        let mut padding = [0usize; 4];
        let mut border_cells = [0usize; 4];
        let mut style = inherited.clone();
        let mut action_label = None;
        let mut terminal_icon_action = false;
        let mut heading = None;
        match node.value() {
            Node::Text(t) => {
                self.set_paint(inherited);
                match inherited.white_space {
                    crate::css::WhiteSpace::Normal => self.normal_node(node.id(), t)?,
                    crate::css::WhiteSpace::Preserve => self.pre(t)?,
                    crate::css::WhiteSpace::PreserveWrap => self.pre_wrap(t)?,
                    crate::css::WhiteSpace::PreserveLines => self.flow(t, true)?,
                }
                return Ok(());
            }
            Node::Element(el) => {
                let tag = el.name();
                let element = ElementRef::wrap(node).expect("element node");
                if skips_layout(element) {
                    return Ok(());
                }
                if self.hoisted.contains(&node.id()) && self.hoisting != Some(node.id()) {
                    return Ok(());
                }
                style = self.sheet.style_allowed(
                    element,
                    inherited,
                    self.policy
                        .inline(el.attr("style").unwrap_or(""), false, true, None),
                );
                if self.page.reader {
                    if reader::secondary(element) || style.fixed {
                        return Ok(());
                    }
                    reader::style(&mut style, tag);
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
                    let available = old_width.saturating_sub(old_left).max(1);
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
                    let width = width.clamp(1, content);
                    let spare = content - width;
                    let auto_left = if style.auto_margin_left {
                        spare / if style.auto_margin_right { 2 } else { 1 }
                    } else {
                        0
                    };
                    self.left = old_left + margin_left + auto_left + border_cells[3] + padding[3];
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
                action_label = self.paint_element(element, &style)?;
            }
            _ => {}
        }
        let name = ElementRef::wrap(node).map_or("", |e| e.value().name());
        let table = name == "table";
        if let Some(summary) = self.closed_summary(node) {
            self.walk(summary, depth + 1, &style)?;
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
        if let Some((label, _)) = action_label.filter(|(_, glyphs)| *glyphs == self.visible_glyphs)
        {
            let label = safe_text(&painted_label(label, node));
            if !label.trim().is_empty() {
                self.set_paint(&style);
                self.normal(" ")?;
                self.normal(&label)?;
            }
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
                for _ in used..height {
                    self.flush()?;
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
            if !(marker_joined && self.marker_only_line()) {
                self.blank(style.margin[2])?;
            }
        }
        Ok(())
    }
}
#[cfg(test)]
pub fn render(html: &[u8], width: usize) -> Result<Page> {
    render_resources(html, width, &Default::default())
}
#[cfg(test)]
pub fn render_resources(
    html: &[u8],
    width: usize,
    resources: &std::collections::BTreeMap<String, String>,
) -> Result<Page> {
    render_with_policy(html, width, resources, "https://metis.invalid/", &[])
}
pub fn render_with_policy(
    html: &[u8],
    width: usize,
    resources: &std::collections::BTreeMap<String, String>,
    document_url: &str,
    headers: &[String],
) -> Result<Page> {
    render_with_policy_in_mode(
        html,
        width,
        resources,
        document_url,
        headers,
        crate::limits::ResourceMode::Standard,
    )
}
pub fn render_with_policy_in_mode(
    html: &[u8],
    width: usize,
    resources: &std::collections::BTreeMap<String, String>,
    document_url: &str,
    headers: &[String],
    mode: crate::limits::ResourceMode,
) -> Result<Page> {
    render_with_styles(
        html,
        width,
        crate::css_import::Sources {
            raw: resources,
            expanded: &Default::default(),
        },
        document_url,
        headers,
        mode,
    )
}
pub fn render_with_styles(
    html: &[u8],
    width: usize,
    sources: crate::css_import::Sources<'_>,
    document_url: &str,
    headers: &[String],
    mode: crate::limits::ResourceMode,
) -> Result<Page> {
    let parsed = ParsedDocument::parse(html, mode)?;
    render_parsed(&parsed, width, sources, document_url, headers)
}

/// Parsed layout input. Recompute CSS and page state for each viewport.
pub struct ParsedDocument {
    document: Html,
    link_index: std::rc::Rc<links::Index>,
    text_cache: Option<std::rc::Rc<std::cell::RefCell<incremental::TextCache>>>,
    inline_position: bool,
    has_scopes: bool,
    live: bool,
    bytes: usize,
    nodes: usize,
}

impl ParsedDocument {
    pub fn parse(html: &[u8], mode: crate::limits::ResourceMode) -> Result<Self> {
        if html.len() > mode.page_bytes_ceiling() {
            bail!("HTML exceeds input limit");
        }
        let text = String::from_utf8_lossy(html);
        let document = Html::parse_document(&text);
        let nodes = document.tree.nodes().count();
        if nodes > MAX_NODES {
            bail!("DOM node limit exceeded");
        }
        Ok(Self {
            link_index: std::rc::Rc::new(links::Index::new(&document)),
            text_cache: None,
            // Text-only snapshot updates cannot change style attributes.
            inline_position: document
                .tree
                .nodes()
                .filter_map(ElementRef::wrap)
                .any(|el| {
                    el.value().attr("style").is_some_and(|s| {
                        s.as_bytes()
                            .windows(8)
                            .any(|w| w.eq_ignore_ascii_case(b"position"))
                    })
                }),
            document,
            has_scopes: false,
            live: false,
            // Limit both markup size and expansion from many small elements.
            bytes: html.len(),
            nodes,
        })
    }

    /// Keep the last good snapshot and its style scopes after a script failure.
    /// Disclosures now use the same readable fallback as static documents.
    pub fn detach_runtime(&mut self) {
        self.live = false;
    }

    pub fn cacheable(&self) -> bool {
        self.bytes <= 512 * 1024 && self.nodes <= 6000
    }

    /// Larger trees are only retained after the worker sees repeated layout
    /// requests for a static document with no JavaScript heap to compete with.
    pub fn cacheable_for_static_reflow(&self) -> bool {
        self.bytes <= 1536 * 1024 && self.nodes <= 32_000
    }
}

pub fn render_parsed(
    parsed: &ParsedDocument,
    viewport: impl Into<crate::Viewport>,
    sources: crate::css_import::Sources<'_>,
    document_url: &str,
    headers: &[String],
) -> Result<Page> {
    render_parsed_view(
        parsed,
        viewport.into(),
        sources,
        document_url,
        headers,
        false,
    )
}

pub fn render_parsed_view(
    parsed: &ParsedDocument,
    viewport: crate::Viewport,
    sources: crate::css_import::Sources<'_>,
    document_url: &str,
    headers: &[String],
    reader: bool,
) -> Result<Page> {
    let width = viewport.columns;
    let document = &parsed.document;
    let resources = sources.raw;
    let policies = crate::csp::combined(document, headers)?;
    let policy = crate::csp::Policy::new(document_url, &policies);
    let mut base_url = document_url.to_owned();
    if let Some(base) = document
        .select(&Selector::parse("base[href]").expect("selector"))
        .find(|node| crate::html_tree::active(*node))
    {
        if let Some(href) = base.value().attr("href") {
            if let Ok(target) = url::Url::parse(document_url).and_then(|u| u.join(href)) {
                if policy.base(&target) {
                    base_url = target.to_string();
                }
            }
        }
    }
    let title = Selector::parse("title")
        .ok()
        .and_then(|s| {
            document
                .select(&s)
                .find(|node| crate::html_tree::active(*node))
                .map(|e| {
                    safe_text(&e.text().collect::<String>())
                        .replace(['\n', '\t'], " ")
                        .chars()
                        .take(512)
                        .collect()
                })
        })
        .unwrap_or_default();
    let has_script = document.tree.nodes().any(|n| {
        ElementRef::wrap(n)
            .is_some_and(|e| e.value().name() == "script" && crate::html_tree::active(e))
    });
    let mut sheet = scopes::Sheets::new(viewport, document, parsed.has_scopes);
    let mut requested = Vec::new();
    // Module hints only use request slots the stylesheets and scripts left over.
    let mut hints = Vec::new();
    for node in document
        .select(&Selector::parse("style,link,script[src]").expect("static selector"))
        .filter(|node| crate::html_tree::active(*node))
    {
        match node.value().name() {
            "style" if sheet.matches_media(node.value().attr("media")) => {
                let text = node.text().collect::<String>();
                if policy.inline(&text, false, false, node.value().attr("nonce")) {
                    sheet.add_inline(node, &text);
                }
            }
            // Module graph hints: fetched like scripts so the worker can resolve `import`
            // from this prefetched set without any network access of its own.
            "link"
                if node.value().attr("rel").is_some_and(|r| {
                    r.split_whitespace()
                        .any(|s| s.eq_ignore_ascii_case("modulepreload"))
                }) =>
            {
                if let Some(href) = node.value().attr("href") {
                    hints.push(Resource {
                        target: href.into(),
                        script: true,
                        nonce: node.value().attr("nonce").map(str::to_owned),
                        integrity: node.value().attr("integrity").map(str::to_owned),
                        use_credentials: node
                            .value()
                            .attr("crossorigin")
                            .is_some_and(|value| value.eq_ignore_ascii_case("use-credentials")),
                        cors: true,
                    });
                }
            }
            "link"
                if node.value().attr("rel").is_some_and(|r| {
                    r.split_whitespace()
                        .any(|s| s.eq_ignore_ascii_case("stylesheet"))
                }) =>
            {
                if let Some(href) = node.value().attr("href") {
                    if url::Url::parse(&base_url)
                        .and_then(|u| u.join(href))
                        .is_ok_and(|u| policy.resource(&u, false, node.value().attr("nonce")))
                    {
                        if let Some(content) = resources.get(href).filter(|body| {
                            node.value().attr("disabled").is_none()
                                && sheet.matches_media(node.value().attr("media"))
                                && node
                                    .value()
                                    .attr("integrity")
                                    .is_none_or(|s| crate::csp::integrity_matches(s, body))
                        }) {
                            sheet
                                .document
                                .add(sources.expanded.get(href).unwrap_or(content));
                        }
                    }
                    if requested.len() < 32 {
                        requested.push(Resource {
                            target: href.into(),
                            script: false,
                            nonce: node.value().attr("nonce").map(str::to_owned),
                            integrity: node.value().attr("integrity").map(str::to_owned),
                            use_credentials: node
                                .value()
                                .attr("crossorigin")
                                .is_some_and(|value| value.eq_ignore_ascii_case("use-credentials")),
                            cors: node.value().attr("crossorigin").is_some(),
                        });
                    }
                }
            }
            "script" => {
                if let Some(src) = node.value().attr("src") {
                    if requested.len() < 32 {
                        requested.push(Resource {
                            target: src.into(),
                            script: true,
                            nonce: node.value().attr("nonce").map(str::to_owned),
                            integrity: node.value().attr("integrity").map(str::to_owned),
                            use_credentials: node
                                .value()
                                .attr("crossorigin")
                                .is_some_and(|v| v.eq_ignore_ascii_case("use-credentials")),
                            cors: node.value().attr("crossorigin").is_some()
                                || node
                                    .value()
                                    .attr("type")
                                    .is_some_and(|v| v.eq_ignore_ascii_case("module")),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    for hint in hints {
        if requested.len() < 32 {
            requested.push(hint);
        }
    }
    let mut layout = Layout {
        page: Page {
            version: 1,
            title,
            resources: requested,
            csp: false,
            policies,
            base_url,
            url: document_url.into(),
            warnings: if has_script {
                vec!["JavaScript not executed yet".into()]
            } else {
                vec![]
            },
            ..Page::default()
        },
        line: String::new(),
        cells: 0,
        width: width.clamp(10, 240),
        page_width: width.clamp(10, 240),
        nested: 0,
        link_index: parsed.link_index.clone(),
        text_cache: parsed.text_cache.clone(),
        left: 0,
        space: false,
        visited: 0,
        visible_glyphs: 0,
        painting: true,
        sheet: std::rc::Rc::new(sheet),
        style: TextStyle::default(),
        policy,
        fill_items: Vec::new(),
        hoisted: Vec::new(),
        header_rows: 0,
        sunk: Vec::new(),
        hoisting: None,
        live: parsed.live,
    };
    if let Some((root, parent, depth)) = reader.then(|| layout.reading_root(document)).flatten() {
        layout.page.reader = true;
        layout.text_cache = None;
        layout.left = width.saturating_sub(88).min(16) / 2;
        layout.width = layout.width.min(layout.left + 88);
        layout.walk(*root, depth, &parent)?;
        if layout.visible_glyphs == 0 {
            drop(layout);
            return render_parsed(parsed, viewport, sources, document_url, headers);
        }
    } else {
        if parsed.inline_position || layout.sheet.may_have_fixed() {
            layout.hoist_top_fixed(document)?;
            layout.header_rows = layout.page.lines.len();
        }
        layout.walk(document.tree.root(), 0, &crate::css::Style::default())?;
    }
    // Banners first, then the pinned launchers, so that the pinned rows are the last ones.
    let mut sunk = std::mem::take(&mut layout.sunk);
    sunk.sort_by_key(|item| item.3);
    let mut dock = None;
    for (id, parent, depth, pinned) in sunk {
        if let Some(node) = document.tree.get(id) {
            layout.boundary()?;
            if pinned && dock.is_none() {
                dock = Some(layout.page.lines.len());
            }
            layout.hoisting = Some(id);
            layout.walk(node, depth, &parent)?;
            layout.hoisting = None;
        }
    }
    layout.boundary()?;
    // At most eight rows (a launcher with its invitation bubble), and only if something was laid out there.
    layout.page.dock = dock.filter(|&start| {
        start < layout.page.lines.len() && layout.page.lines.len() - start <= MAX_DOCK_ROWS
    });
    // An empty trailing link can still point to the current line.
    if layout.page.lines.is_empty()
        || layout
            .page
            .links
            .iter()
            .any(|l| l.line >= layout.page.lines.len())
        || layout
            .page
            .images
            .iter()
            .any(|i| i.line >= layout.page.lines.len())
    {
        layout.flush()?;
    }
    layout.page.headings.sort_unstable();
    layout.page.headings.dedup();
    // A cosmetic pass must never be able to invalidate a page: keep the result only if it validates.
    if layout
        .page
        .lines
        .iter()
        .any(|line| line.trim_start().starts_with('[') || line.contains('•'))
    {
        let mut joined = layout.page.clone();
        join_stranded_markers(&mut joined);
        if joined.validate().is_ok() {
            layout.page = joined;
        }
    }
    compact_blank_runs(&mut layout.page);
    drop_invisible_text_colors(&mut layout.page);
    layout.page.validate()?;
    Ok(layout.page)
}
/// What an image paints in a terminal: its alt text, or a placeholder. A small image with no alt
/// text (a logo, spacer or tracking pixel) gets one cell instead of "[image]", which would otherwise
/// widen it into a bordered box several times its own size.
fn image_label<'a>(element: &'a scraper::node::Element, style: &crate::css::Style) -> &'a str {
    if let Some(alt) = element.attr("alt") {
        return alt;
    }
    if matches!(style.width, Some(crate::css::Length::Cells(n)) if n <= 4) {
        "▪"
    } else {
        "[image]"
    }
}
