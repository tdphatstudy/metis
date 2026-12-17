//! Terminal layout owned by Metis. HTML parsing is delegated to html5ever via scraper.
mod incremental;
mod links;
mod scopes;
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
    pub links: Vec<Link>,
    pub warnings: Vec<String>,
    pub runs: Vec<TextRun>,
    pub resources: Vec<Resource>,
    pub url: String,
    pub forms: Vec<crate::forms::Form>,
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
    /// The element has a `crossorigin` attribute, so the response must grant access.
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
            for field in &form.fields {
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
            .or_else(|| options().next())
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
    fn push(&mut self, c: char) -> Result<()> {
        let start = self.line.len();
        self.line.push(c);
        if !c.is_whitespace() {
            self.visible_glyphs += 1;
        }
        self.record_style(start)
    }
    fn record_style(&mut self, start: usize) -> Result<()> {
        if self.style != TextStyle::default() {
            let end = self.line.len();
            let line = self.page.lines.len();
            if let Some(last) = self
                .page
                .runs
                .last_mut()
                .filter(|r| r.line == line && r.end == start && r.style == self.style)
            {
                last.end = end;
            } else {
                if self.page.runs.len() >= 100_000 {
                    bail!("Style complexity limit exceeded");
                }
                self.page.runs.push(TextRun {
                    line,
                    start,
                    end,
                    style: self.style.clone(),
                });
            }
        }
        Ok(())
    }
    fn paint_grapheme(&mut self, grapheme: &str) -> Result<()> {
        if self.painting {
            for c in grapheme.chars() {
                self.push(c)?;
            }
        } else {
            // Reserve the grapheme's terminal cells without exposing its text.
            // Replacing words before wrapping would collapse hidden whitespace.
            for _ in 0..UnicodeWidthStr::width(grapheme) {
                self.push(' ')?;
            }
        }
        Ok(())
    }
    fn set_paint(&mut self, style: &crate::css::Style) {
        self.painting = !style.invisible;
        self.style = if self.painting {
            TextStyle {
                color: style.color.clone(),
                background: style.background.clone(),
                bold: style.bold,
            }
        } else {
            TextStyle::default()
        };
    }
    fn indent(&mut self) -> Result<()> {
        if self.line.is_empty() {
            for _ in 0..self.left {
                self.push(' ')?;
            }
            self.cells = self.left;
        }
        Ok(())
    }
    fn blank(&mut self, n: usize) -> Result<()> {
        self.boundary()?;
        let existing = self
            .page
            .lines
            .iter()
            .rev()
            .take_while(|s| s.is_empty())
            .count();
        for _ in existing..n {
            self.flush()?;
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<()> {
        if self.page.lines.len() >= MAX_LINES {
            bail!("Page exceeds line limit");
        }
        self.page.lines.push(std::mem::take(&mut self.line));
        self.cells = 0;
        self.space = false;
        Ok(())
    }
    /// Kept out of `walk` so deep documents do not pay for it in stack per level.
    #[inline(never)]
    fn paint_control(&mut self, node: NodeRef<'_, Node>) -> Result<()> {
        let Some(element) = ElementRef::wrap(node) else {
            return Ok(());
        };
        let el = element.value();
        if el.name() == "select" {
            return self.normal(&format!("[{} ▾]", select_text(element)));
        }
        if el.attr("type") == Some("hidden") {
            return Ok(());
        }

        let kind = el.attr("type").unwrap_or("text");
        let value = el.attr("value").unwrap_or("");
        let display = match kind {
            "password" => "••••••••",
            "checkbox" | "radio" => {
                if el.attr("checked").is_some() {
                    "x"
                } else {
                    " "
                }
            }
            "submit" | "button" | "reset" => {
                if value.is_empty() {
                    "Submit"
                } else {
                    value
                }
            }
            _ => {
                if value.is_empty() {
                    el.attr("placeholder")
                        .or_else(|| el.attr("aria-label"))
                        .unwrap_or("____________")
                } else {
                    value
                }
            }
        };
        self.normal(&format!("[{display}]"))?;
        Ok(())
    }
    /// A label should join a bare action marker even if its first child is a block.
    fn marker_only_line(&self) -> bool {
        let line = self.line.trim();
        !line.is_empty()
            && line
                .split_whitespace()
                .all(|token| token == "•" || action_marker(token))
    }
    fn boundary(&mut self) -> Result<()> {
        if !self.line.is_empty() {
            self.flush()?;
        }
        self.space = false;
        Ok(())
    }
    fn normal(&mut self, text: &str) -> Result<()> {
        self.flow(text, false)
    }
    fn flow(&mut self, text: &str, preserve_lines: bool) -> Result<()> {
        // Tokenize without losing whitespace boundaries between DOM text nodes.
        let mut word = String::new();
        for c in text.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                if !word.is_empty() {
                    self.word(&word)?;
                    word.clear();
                }
                if preserve_lines && c == '\n' {
                    self.flush()?;
                } else {
                    self.space = true;
                }
            } else if !c.is_control() {
                word.push(c);
            }
        }
        if !word.is_empty() {
            self.word(&word)?;
        }
        Ok(())
    }
    fn word(&mut self, word: &str) -> Result<()> {
        self.indent()?;
        let width = UnicodeWidthStr::width(word);
        // A token wider than the whole box, or one that would push a link marker onto a row of its
        // own, is cut after `/`, `-`, `_` or `.` (the break points UAX #14 allows) instead of
        // inside a word. Only its first piece may be preceded by a space.
        let room = self.width.saturating_sub(self.left);
        let overflows = self.cells + usize::from(self.space) + width > self.width;
        if (width > room || overflows && self.marker_only_line()) && has_break_point(word) {
            for piece in break_pieces(word) {
                self.whole_word(piece)?;
            }
            return Ok(());
        }
        self.whole_word(word)
    }
    fn whole_word(&mut self, word: &str) -> Result<()> {
        self.indent()?;
        let width = UnicodeWidthStr::width(word);
        if self.cells > self.left && self.cells + usize::from(self.space) + width > self.width {
            self.flush()?;
            self.indent()?;
        }
        if self.space && self.cells > self.left {
            self.push(' ')?;
            self.cells += 1;
        }
        for grapheme in word.graphemes(true) {
            let cw = UnicodeWidthStr::width(grapheme);
            if self.cells > self.left && self.cells + cw > self.width {
                self.flush()?;
                self.indent()?;
            }
            self.paint_grapheme(grapheme)?;
            self.cells += cw;
        }
        self.space = false;
        Ok(())
    }
    /// Keeps spaces and line breaks, and moves a word that does not fit to the next row. Spaces at
    /// the end of a full row hang there instead of starting the next one.
    fn pre_wrap(&mut self, text: &str) -> Result<()> {
        let mut word = String::new();
        for grapheme in text.graphemes(true) {
            let space = matches!(grapheme, " " | "\t");
            if !space && !matches!(grapheme, "\n" | "\r\n") {
                word.push_str(grapheme);
                continue;
            }
            self.kept_word(&mut word)?;
            if !space || self.cells < self.width {
                self.pre(grapheme)?;
            }
        }
        self.kept_word(&mut word)
    }
    fn kept_word(&mut self, word: &mut String) -> Result<()> {
        word.retain(|c| !c.is_control());
        if !word.is_empty() {
            self.word(word)?;
            word.clear();
        }
        Ok(())
    }
    fn pre(&mut self, text: &str) -> Result<()> {
        for grapheme in text.graphemes(true) {
            match grapheme {
                "\n" | "\r\n" => self.flush()?,
                "\t" => {
                    self.indent()?;
                    let n = 4 - (self.cells - self.left) % 4;
                    for _ in 0..n {
                        self.push(' ')?;
                    }
                    self.cells += n;
                }
                g if !g.chars().any(char::is_control) => {
                    self.indent()?;
                    self.paint_grapheme(g)?;
                    self.cells += UnicodeWidthStr::width(g);
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn table(
        &mut self,
        node: NodeRef<'_, Node>,
        parent: &crate::css::Style,
        depth: usize,
    ) -> Result<bool> {
        let element = ElementRef::wrap(node).expect("table element");
        let selector = Selector::parse("tr").expect("selector");
        let rows: Vec<_> = element
            .select(&selector)
            .filter(|row| crate::html_tree::active(*row))
            .filter(|row| {
                row.ancestors()
                    .filter_map(ElementRef::wrap)
                    .find(|e| e.value().name() == "table")
                    .is_some_and(|t| t.id() == node.id())
            })
            .take(1025)
            .filter_map(|row| {
                let group = row
                    .parent()
                    .and_then(ElementRef::wrap)
                    .filter(|group| matches!(group.value().name(), "thead" | "tbody" | "tfoot"));
                let inherited = group.map(|group| self.element_style(group, parent));
                if inherited.as_ref().is_some_and(|style| style.hidden) {
                    return None;
                }
                let style = self.element_style(row, inherited.as_ref().unwrap_or(parent));
                if style.hidden {
                    return None;
                }
                let cells: Vec<_> = row
                    .children()
                    .filter_map(ElementRef::wrap)
                    .filter(|e| matches!(e.value().name(), "td" | "th"))
                    .filter(|cell| !self.element_style(*cell, &style).hidden)
                    .collect();
                (!cells.is_empty()).then_some((cells, style))
            })
            .collect();
        if rows.is_empty() || rows.len() > 1024 {
            return Ok(false);
        }
        // A spacer cell with `colspan` is empty by construction; it can stand in as
        // that many empty columns. Spanning real content is not representable.
        let empty = |cell: &ElementRef<'_>| {
            crate::html_tree::text(*cell).trim().is_empty()
                && !cell.descendants().filter_map(ElementRef::wrap).any(|e| {
                    matches!(
                        e.value().name(),
                        "a" | "img" | "input" | "button" | "select" | "textarea" | "video"
                    )
                })
        };
        let span = |cell: &ElementRef<'_>| {
            cell.value()
                .attr("colspan")
                .and_then(|v| v.trim().parse::<usize>().ok())
                .filter(|n| (2..=16).contains(n))
        };
        if rows.iter().flat_map(|(cells, _)| cells).any(|e| {
            e.value().attr("rowspan").is_some_and(|v| v != "1")
                || e.value()
                    .attr("colspan")
                    .is_some_and(|v| v != "1" && !(span(e).is_some() && empty(e)))
        }) {
            return Ok(false);
        }
        let rows: Vec<_> = rows
            .into_iter()
            .map(|(cells, style)| {
                let cells: Vec<_> = cells
                    .into_iter()
                    .flat_map(|cell| {
                        let repeat = span(&cell).filter(|_| empty(&cell)).unwrap_or(1);
                        std::iter::repeat_n(cell, repeat)
                    })
                    .collect();
                (cells, style)
            })
            .collect();
        let columns = rows.iter().map(|(cells, _)| cells.len()).max().unwrap_or(0);
        if columns == 0 || columns > 16 {
            return Ok(false);
        }
        let left = self.left;
        let limit = self.width;
        let presentation = element.value().attr("role") == Some("presentation")
            || element.value().attr("border") == Some("0")
            || (element.value().attr("cellspacing") == Some("0")
                && element.value().attr("cellpadding") == Some("0")
                && element
                    .select(&Selector::parse("input,select,textarea").expect("selector"))
                    .find(|control| crate::html_tree::active(*control))
                    .is_some());
        let separator = if presentation { "  " } else { " | " };
        let available = limit
            .saturating_sub(left + separator.len() * (columns - 1))
            .max(columns * 3);
        let mut widths = vec![3usize; columns];
        // Unclamped content width per column, to hand out spare room afterwards,
        // and the narrowest an image placeholder can be drawn.
        let mut ideal = vec![3usize; columns];
        let mut image_min = vec![0usize; columns];
        let actions = Selector::parse("a[href],button[data-metis-node-id]:not([disabled])")
            .expect("selector");
        let mut action_number = self.page.links.len();
        for (row, _) in &rows {
            for (col, cell) in row.iter().enumerate() {
                let text = crate::html_tree::text(*cell);
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let width = unicode_width::UnicodeWidthStr::width(text.as_str());
                let mut marker_width = 0usize;
                for action in cell
                    .select(&actions)
                    .filter(|action| crate::html_tree::active(*action))
                {
                    if action
                        .value()
                        .attr("href")
                        .is_some_and(|href| href.len() > 8192)
                    {
                        continue;
                    }
                    action_number += 1;
                    marker_width += action_number.ilog10() as usize + 3;
                }
                widths[col] = widths[col].max((width + marker_width).clamp(3, 40));
                ideal[col] = ideal[col].max(width + marker_width);
                // Replaced controls/images contribute intrinsic width even
                // though their DOM text is empty (notably search forms).
                for control in cell
                    .select(
                        &Selector::parse("input:not([type=hidden]),textarea,select,img")
                            .expect("selector"),
                    )
                    .filter(|control| crate::html_tree::active(*control))
                {
                    let preferred = if control.value().name() == "img" {
                        control
                            .value()
                            .attr("alt")
                            .map_or(8, UnicodeWidthStr::width)
                    } else {
                        24
                    };
                    widths[col] = widths[col].max(preferred.clamp(3, 40));
                    if control.value().name() == "img" {
                        image_min[col] = image_min[col].max(preferred.clamp(3, 8));
                    }
                }
            }
        }
        // A table whose columns cannot fit the container it sits in (a centred
        // 600px column) spreads left and right up to the terminal instead of
        // chopping every word to three cells.
        let (mut left, mut limit, mut available) = (left, limit, available);
        let need: usize = ideal.iter().map(|w| (*w).min(40)).sum();
        if self.nested == 0 && need > available && (left > 0 || limit < self.page_width) {
            let wanted = need.min(
                self.page_width
                    .saturating_sub(separator.len() * (columns - 1)),
            );
            limit = self.page_width;
            left = left.min(limit.saturating_sub(wanted + separator.len() * (columns - 1)));
            available = limit
                .saturating_sub(left + separator.len() * (columns - 1))
                .max(columns * 3);
        }
        let saved = (self.left, self.width);
        self.left = left;
        self.width = limit;
        let requested: Vec<_> = (0..columns)
            .map(|col| {
                rows.iter()
                    .find_map(|(row, style)| self.element_style(*row.get(col)?, style).width)
            })
            .collect();
        if requested.iter().any(Option::is_some) {
            let fixed: usize = requested
                .iter()
                .flatten()
                .map(|w| w.resolve(available))
                .sum();
            let flexible = requested.iter().filter(|w| w.is_none()).count();
            for (col, request) in requested.iter().enumerate() {
                widths[col] = request
                    .map(|w| w.resolve(available))
                    .unwrap_or_else(|| available.saturating_sub(fixed) / flexible.max(1))
                    .max(3);
            }
        }
        if requested.iter().all(Option::is_none) {
            // Columns capped at 40 cells would leave a wide terminal mostly empty
            // beside a long title column: share the spare room among the columns
            // whose text still wants more.
            let mut spare = available.saturating_sub(widths.iter().sum::<usize>());
            while spare > 0 {
                let wanting: Vec<usize> = (0..columns).filter(|&c| widths[c] < ideal[c]).collect();
                if wanting.is_empty() {
                    break;
                }
                let share = (spare / wanting.len()).max(1);
                for col in wanting {
                    let give = share.min(ideal[col] - widths[col]).min(spare);
                    widths[col] += give;
                    spare -= give;
                    if spare == 0 {
                        break;
                    }
                }
            }
        }
        for (width, minimum) in widths.iter_mut().zip(&image_min) {
            *width = (*width).max(*minimum);
        }
        while widths.iter().sum::<usize>() > available {
            let Some((index, _)) = widths
                .iter()
                .enumerate()
                .filter(|(c, w)| **w > 3 && **w > image_min[*c])
                .max_by_key(|(_, w)| **w)
            else {
                break;
            };
            widths[index] -= 1;
        }
        let result = self.columns(
            rows.iter().map(|(cells, style)| (cells.as_slice(), style)),
            depth,
            widths,
            separator,
            0,
            &[],
        );
        (self.left, self.width) = saved;
        result?;
        Ok(true)
    }
    fn columns<'a, 'b, 'c>(
        &mut self,
        rows: impl IntoIterator<Item = (&'b [ElementRef<'a>], &'c crate::css::Style)>,
        depth: usize,
        mut widths: Vec<usize>,
        separator: &str,
        row_gap: usize,
        places: &[Place],
    ) -> Result<()>
    where
        'a: 'b,
    {
        struct Cell {
            valign: crate::css::Align,
            lines: Vec<String>,
            runs: Vec<TextRun>,
            links: Vec<(usize, usize)>,
            images: Vec<(usize, usize)>,
            videos: Vec<(usize, usize)>,
            backgrounds: Vec<Background>,
            borders: Vec<Border>,
            align: u8,
        }
        self.boundary()?;
        let table_base = self.page.lines.len();
        let left = self.left;
        let limit = self.width;
        let mut rendered = Vec::new();
        let mut ordinal = 0;
        for (row, parent) in rows {
            let mut cells = Vec::new();
            for (column, cell) in row.iter().enumerate() {
                let place = places.get(ordinal).copied().unwrap_or_default();
                ordinal += 1;
                let first_run = self.page.runs.len();
                let first_link = self.page.links.len();
                let first_image = self.page.images.len();
                let first_video = self.page.videos.len();
                let first_background = self.page.backgrounds.len();
                let first_border = self.page.borders.len();
                self.left = 0;
                self.width = widths[column];
                self.nested += 1;
                let walked = self.walk(**cell, depth, parent);
                self.nested -= 1;
                walked?;
                self.boundary()?;
                let mut lines = self.page.lines.split_off(table_base);
                if lines.is_empty() {
                    lines.push(String::new());
                }
                let mut runs = self.page.runs.split_off(first_run);
                for run in &mut runs {
                    run.line -= table_base;
                }
                let mut backgrounds = self.page.backgrounds.split_off(first_background);
                for paint in &mut backgrounds {
                    paint.line -= table_base;
                }
                let mut borders = self.page.borders.split_off(first_border);
                for border in &mut borders {
                    border.line -= table_base;
                }
                let links = (first_link..self.page.links.len())
                    .map(|i| (i, self.page.links[i].line.saturating_sub(table_base)))
                    .collect();
                let images = (first_image..self.page.images.len())
                    .map(|i| (i, self.page.images[i].line.saturating_sub(table_base)))
                    .collect();
                let videos = (first_video..self.page.videos.len())
                    .map(|i| (i, self.page.videos[i].line.saturating_sub(table_base)))
                    .collect();
                for line in &lines {
                    widths[column] =
                        widths[column].max(unicode_width::UnicodeWidthStr::width(line.as_str()));
                }
                let align = place.halign.unwrap_or(match cell.value().attr("align") {
                    Some("center") => 1,
                    Some("right") => 2,
                    _ => 0,
                });
                cells.push(Cell {
                    valign: place.valign,
                    lines,
                    runs,
                    links,
                    images,
                    videos,
                    backgrounds,
                    borders,
                    align,
                });
            }
            rendered.push(cells);
        }
        self.left = left;
        self.width = limit;
        self.style = TextStyle::default();
        for mut row in rendered {
            let base =
                self.page.lines.len() + usize::from(self.page.lines.len() > table_base) * row_gap;
            let height = row.iter().map(|c| c.lines.len()).max().unwrap_or(1);
            // `align-items`/`align-self`: shorter items sit at the centre or end of
            // the row. The default stretch (and start) keeps every cell on top.
            for cell in &mut row {
                let spare = height - cell.lines.len();
                let shift = match cell.valign {
                    crate::css::Align::Center => spare / 2,
                    crate::css::Align::End => spare,
                    _ => 0,
                };
                if shift == 0 {
                    continue;
                }
                cell.lines
                    .splice(0..0, std::iter::repeat_n(String::new(), shift));
                for run in &mut cell.runs {
                    run.line += shift;
                }
                for paint in &mut cell.backgrounds {
                    paint.line += shift;
                }
                for border in &mut cell.borders {
                    border.line += shift;
                }
                for entry in cell
                    .links
                    .iter_mut()
                    .chain(&mut cell.images)
                    .chain(&mut cell.videos)
                {
                    entry.1 += shift;
                }
            }
            for cell in &row {
                for &(index, relative) in &cell.links {
                    self.page.links[index].line = base + relative;
                }
                for &(index, relative) in &cell.videos {
                    self.page.videos[index].line = base + relative;
                }
                for &(index, relative) in &cell.images {
                    self.page.images[index].line = base + relative;
                }
            }
            if base > table_base {
                for _ in 0..row_gap {
                    self.flush()?;
                }
            }
            let base = self.page.lines.len();
            let mut column = left;
            for (index, cell) in row.iter().enumerate() {
                for paint in &cell.backgrounds {
                    let mut paint = paint.clone();
                    paint.line += base;
                    paint.column += column;
                    self.page.backgrounds.push(paint);
                }
                for border in &cell.borders {
                    let mut border = border.clone();
                    border.line += base;
                    border.column += column;
                    self.page.borders.push(border);
                }
                column += widths[index] + UnicodeWidthStr::width(separator);
            }
            for y in 0..height {
                if self.page.lines.len() >= MAX_LINES {
                    bail!("Table line limit exceeded");
                }
                let mut line = " ".repeat(left);
                for (col, cell) in row.iter().enumerate() {
                    if col > 0 {
                        line.push_str(separator);
                    }
                    let text = cell.lines.get(y).map(String::as_str).unwrap_or("");
                    let width = UnicodeWidthStr::width(text);
                    let alignment_width = cell
                        .borders
                        .iter()
                        .map(|border| border.column + border.width)
                        .max()
                        .unwrap_or(widths[col])
                        .min(widths[col]);
                    let leading = match cell.align {
                        1 => alignment_width.saturating_sub(width) / 2,
                        2 => alignment_width.saturating_sub(width),
                        _ => 0,
                    };
                    line.extend(std::iter::repeat_n(' ', leading));
                    let offset = line.len();
                    line.push_str(text);
                    for run in cell.runs.iter().filter(|run| run.line == y) {
                        let mut run = run.clone();
                        run.line = base + y;
                        run.start += offset;
                        run.end += offset;
                        self.page.runs.push(run);
                    }
                    if col + 1 < row.len() {
                        line.extend(std::iter::repeat_n(
                            ' ',
                            widths[col].saturating_sub(width + leading),
                        ));
                    }
                }
                self.page.lines.push(line);
            }
        }
        Ok(())
    }
    /// Intrinsic (min-content, max-content, is-block) outer widths in cells.
    fn intrinsic(
        &self,
        element: ElementRef<'_>,
        parent: &crate::css::Style,
        depth: usize,
        budget: &mut usize,
    ) -> (usize, usize, bool) {
        use crate::css::Length;
        if skips_layout(element) {
            return (0, 0, false);
        }
        if *budget == 0 || depth > 64 {
            return (1, 16, false);
        }
        *budget -= 1;
        let style = self.element_style(element, parent);
        if style.hidden {
            return (0, 0, false);
        }
        let tag = element.value().name();
        let block = style.block.unwrap_or_else(|| is_block_tag(tag));
        let summary = self.closed_summary(*element);
        let children = || {
            element
                .children()
                .filter(|child| summary.is_none_or(|shown| shown.id() == child.id()))
        };
        let borders = style.borders[1].cells() + style.borders[3].cells();
        let inner_edges = style.padding[1] + style.padding[3] + borders;
        let outer_edges = inner_edges + style.margin[1] + style.margin[3];
        let word_width = |text: &str| UnicodeWidthStr::width(text);
        let (mut min, mut max) = match tag {
            "br" | "hr" => (0, 0),
            "img" | "video" | "canvas" => {
                let alt = element.value().attr("alt").unwrap_or("").trim();
                let longest = alt.split_whitespace().map(word_width).max().unwrap_or(0);
                (longest.min(12), word_width(alt).min(48))
            }
            "input" if element.value().attr("type") == Some("hidden") => (0, 0),
            "select" => {
                let width = word_width(&select_text(element)) + 4;
                (width.min(12), width)
            }
            "input" | "textarea" => (8, 24),
            _ if style.flex || style.grid => {
                let mut min = 0;
                let mut max = 0;
                let mut count = 0usize;
                for child in children() {
                    let (cmin, cmax) = match child.value() {
                        Node::Text(text) => {
                            let words = text.split_whitespace().collect::<Vec<_>>();
                            (
                                words.iter().map(|w| word_width(w)).max().unwrap_or(0),
                                if words.is_empty() {
                                    0
                                } else {
                                    word_width(&words.join(" "))
                                },
                            )
                        }
                        Node::Element(_) => {
                            let child = ElementRef::wrap(child).expect("element");
                            let (cmin, cmax, _) = self.intrinsic(child, &style, depth + 1, budget);
                            (cmin, cmax)
                        }
                        _ => (0, 0),
                    };
                    if cmax == 0 {
                        continue;
                    }
                    min = min.max(cmin);
                    max += cmax;
                    count += 1;
                }
                (min, max + style.column_gap * count.saturating_sub(1))
            }
            _ => {
                let mut min = 0;
                let mut max = 0;
                let mut line = 0;
                for child in children() {
                    match child.value() {
                        Node::Text(text) => {
                            let words = text.split_whitespace().collect::<Vec<_>>();
                            if words.is_empty() {
                                continue;
                            }
                            min = min.max(words.iter().map(|w| word_width(w)).max().unwrap_or(0));
                            line += word_width(&words.join(" "));
                            if text.ends_with(char::is_whitespace) {
                                line += 1;
                            }
                        }
                        Node::Element(_) => {
                            let child = ElementRef::wrap(child).expect("element");
                            if child.value().name() == "br" {
                                max = max.max(line);
                                line = 0;
                                continue;
                            }
                            let (cmin, cmax, cblock) =
                                self.intrinsic(child, &style, depth + 1, budget);
                            min = min.max(cmin);
                            if cblock {
                                max = max.max(line).max(cmax);
                                line = 0;
                            } else {
                                line += cmax;
                            }
                        }
                        _ => {}
                    }
                }
                (min, max.max(line))
            }
        };
        if matches!(tag, "a" | "button") || self.summary_open(element).is_some() {
            // Numbered terminal actions add a `[n] ` marker.
            // The marker is glued to the first word: "[16]41" cannot be split.
            let marker = (self.page.links.len() + 1).ilog10() as usize + 3;
            max += marker;
            min = (min + marker).max(5);
        }
        let box_adjust = |n: usize| {
            if style.border_box {
                n.saturating_sub(inner_edges)
            } else {
                n
            }
        };
        if let Some(Length::Cells(n)) = style.width {
            // The CSS width wins, except that it never chops a word shorter than
            // WORD_FLOOR: the content's own minimum keeps it whole.
            min = box_adjust(n).max(min.min(WORD_FLOOR));
            max = min;
        }
        if let Some(Length::Cells(n)) = style.max_width {
            max = max.min(box_adjust(n));
            min = min.min(max);
        }
        if let Some(Length::Cells(n)) = style.min_width {
            min = min.max(box_adjust(n));
            max = max.max(min);
        }
        if matches!(tag, "img" | "video") {
            // The alt text is painted in cells whatever the CSS pixel size says.
            let longest = image_label(element.value(), &style)
                .split_whitespace()
                .map(word_width)
                .max()
                .unwrap_or(0)
                .min(12);
            min = min.max(longest);
            max = max.max(min);
        }
        if matches!(tag, "a" | "button") && crate::html_tree::text(element).trim().is_empty() {
            // Icon-only actions paint their aria-label or title after a marker.
            if let Some(label) = action_label_for(element) {
                let label = label.trim();
                let longest = label.split_whitespace().map(word_width).max().unwrap_or(0);
                max = max.max(word_width(label) + 5);
                min = min.max(longest + 5);
            }
        }
        (
            min + outer_edges,
            max + outer_edges,
            block && !style.inline_box,
        )
    }
    /// Widens a narrow explicit block width so no word (or image alt text) is chopped.
    /// The text an image paints. Kept out of `walk` so deep documents do not pay for it in stack
    /// per level.
    #[inline(never)]
    fn image_text<'a>(
        &self,
        el: &'a scraper::node::Element,
        style: &crate::css::Style,
    ) -> std::borrow::Cow<'a, str> {
        let label = image_label(el, style);
        let repeats_link = el.attr("alt").is_some()
            && self
                .link_index
                .texts
                .contains(&label.split_whitespace().collect::<Vec<_>>().join(" "));
        if repeats_link {
            return "▪".into();
        }
        // A long description (photo captions, accessibility prose) would fill the screen; the
        // image preview shows it whole.
        const LABEL_LIMIT: usize = 80;
        if label.chars().count() > LABEL_LIMIT {
            let end = label
                .char_indices()
                .nth(LABEL_LIMIT - 1)
                .map_or(label.len(), |(i, _)| i);
            return format!("{}…", label[..end].trim_end()).into();
        }
        label.into()
    }
    /// Kept out of `walk` so deep documents do not pay for it in stack per level.
    #[inline(never)]
    fn word_floor(
        &self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
        depth: usize,
        width: usize,
    ) -> usize {
        let mut width = width;
        if style.width.is_some()
            && style.max_width.is_none()
            && style.min_width.is_none()
            && width < WORD_FLOOR
        {
            width = width.max(self.longest_word(element, style, depth).min(WORD_FLOOR));
        }
        // An image paints its alt text, so a 24px avatar still needs the longest alt
        // word (up to twelve cells) to avoid one letter per line.
        if matches!(element.value().name(), "img" | "video") {
            let longest = image_label(element.value(), style)
                .split_whitespace()
                .map(UnicodeWidthStr::width)
                .max()
                .unwrap_or(0);
            width = width.max(longest.min(WORD_FLOOR));
        }
        width
    }
    /// The longest unbreakable word under `element`, ignoring the element's own CSS
    /// width (which is what a narrow explicit width would otherwise cut it down to).
    fn longest_word(
        &self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
        depth: usize,
    ) -> usize {
        let mut longest = 0;
        let mut budget = 400;
        for child in element.children() {
            match child.value() {
                Node::Text(text) => {
                    longest = longest.max(
                        text.split_whitespace()
                            .map(UnicodeWidthStr::width)
                            .max()
                            .unwrap_or(0),
                    );
                }
                Node::Element(_) => {
                    if let Some(child) = ElementRef::wrap(child) {
                        longest =
                            longest.max(self.intrinsic(child, style, depth + 1, &mut budget).0);
                    }
                }
                _ => {}
            }
        }
        longest
    }
    /// A real flex row: basis, grow, shrink, wrap and justify-content.
    fn flex_row(
        &mut self,
        children: &[ElementRef<'_>],
        styles: &[crate::css::Style],
        style: &crate::css::Style,
        depth: usize,
    ) -> Result<()> {
        struct Item {
            basis: usize,
            min: usize,
            max: usize,
            grow: f32,
            shrink: f32,
            auto_left: bool,
            auto_right: bool,
            valign: crate::css::Align,
        }
        let available = self.width.saturating_sub(self.left).max(1);
        let gap = style.column_gap.min(available / 4);
        let mut items = Vec::with_capacity(children.len());
        for (child, child_style) in children.iter().zip(styles) {
            let mut budget = 2000;
            let (intrinsic_min, intrinsic_max, _) =
                self.intrinsic(*child, style, depth, &mut budget);
            let extras = child_style.margin[1]
                + child_style.margin[3]
                + if child_style.border_box {
                    0
                } else {
                    child_style.padding[1]
                        + child_style.padding[3]
                        + child_style.borders[1].cells()
                        + child_style.borders[3].cells()
                };
            let outer = |length: crate::css::Length| length.resolve(available) + extras;
            let basis = match child_style.flex_basis.or(child_style.width) {
                Some(length) => outer(length),
                None => intrinsic_max,
            };
            // `min-width: 0` lets a browser squeeze an item to nothing while its pixel
            // sizes still fit; cells are far coarser, so keep the longest word whole.
            let mut min = match child_style.min_width {
                Some(length) if length.resolve(available) > 0 => outer(length),
                Some(_) => intrinsic_min.min(basis.max(1)) + extras,
                // An explicit width never chops a word: keep the longest one whole,
                // up to a dozen cells, whatever the CSS pixel size says.
                None if child_style.width.is_some() => intrinsic_min.min(basis.max(WORD_FLOOR)),
                None => intrinsic_min,
            };
            let max = child_style.max_width.map_or(usize::MAX, outer);
            // An icon-only action paints its label in the terminal, so its CSS
            // icon size must not squeeze that text into a few cells.
            let icon_action = matches!(child.value().name(), "a" | "button")
                && crate::html_tree::text(*child).trim().is_empty()
                && action_label_for(*child).is_some();
            let basis = if icon_action {
                min = intrinsic_min;
                basis.max(intrinsic_max)
            } else {
                basis
            };
            // An image paints its alt text in cells; a 24px avatar must not wrap the
            // label one character per line.
            if matches!(child.value().name(), "img" | "video") {
                min = min.max(intrinsic_min);
            }
            // A nested row that does not wrap (a navigation bar) and fits the line by itself is
            // not squeezed until its labels wrap: its neighbours move to the next line instead.
            if child_style.flex && !child_style.flex_wrap && child_style.width.is_none() {
                min = min.max(basis.min(available));
            }
            min = min.min(max).min(available);
            items.push(Item {
                basis: basis.clamp(min.max(1), max.max(1)).min(available.max(1)),
                min: min.max(1),
                max,
                grow: child_style.flex_grow,
                shrink: child_style.flex_shrink.unwrap_or(1.0),
                auto_left: child_style.auto_margin_left,
                auto_right: child_style.auto_margin_right,
                valign: child_style.align_self.unwrap_or(style.align_items),
            });
        }
        // Group into lines. Terminals cannot scroll horizontally, so a row that
        // cannot fit even at minimum sizes wraps like `flex-wrap: wrap`.
        let total_basis: usize =
            items.iter().map(|i| i.basis).sum::<usize>() + gap * items.len().saturating_sub(1);
        let total_min: usize =
            items.iter().map(|i| i.min).sum::<usize>() + gap * items.len().saturating_sub(1);
        let one_line = if style.flex_wrap {
            total_basis <= available
        } else {
            total_basis <= available || total_min <= available
        };
        let mut lines: Vec<std::ops::Range<usize>> = Vec::new();
        if one_line {
            lines.push(0..items.len());
        } else {
            let mut start = 0;
            let mut used = 0;
            for (index, item) in items.iter().enumerate() {
                let needed = item.basis + if index > start { gap } else { 0 };
                if index > start && used + needed > available {
                    lines.push(start..index);
                    start = index;
                    used = item.basis;
                } else {
                    used += needed;
                }
            }
            lines.push(start..items.len());
        }
        for (line_index, range) in lines.into_iter().enumerate() {
            let line = &mut items[range.clone()];
            let count = line.len();
            let gaps = gap * count.saturating_sub(1);
            let mut sizes: Vec<usize> = line.iter().map(|i| i.basis).collect();
            let used: usize = sizes.iter().sum::<usize>() + gaps;
            if used < available {
                let mut free = available - used;
                let mut frozen = vec![false; count];
                for _ in 0..count {
                    let weight: f32 = (0..count)
                        .filter(|&i| !frozen[i] && line[i].grow > 0.0 && sizes[i] < line[i].max)
                        .map(|i| line[i].grow)
                        .sum();
                    if weight <= 0.0 || free == 0 {
                        break;
                    }
                    let pool = free;
                    for i in 0..count {
                        if frozen[i] || line[i].grow <= 0.0 || sizes[i] >= line[i].max {
                            continue;
                        }
                        let share = (pool as f32 * line[i].grow / weight).floor() as usize;
                        let add = share.min(line[i].max - sizes[i]).min(free);
                        sizes[i] += add;
                        free -= add;
                        if sizes[i] >= line[i].max {
                            frozen[i] = true;
                        }
                    }
                    // Hand out the rounding remainder one cell at a time.
                    for i in 0..count {
                        if free == 0 {
                            break;
                        }
                        if line[i].grow > 0.0 && sizes[i] < line[i].max {
                            sizes[i] += 1;
                            free -= 1;
                        }
                    }
                }
            } else if used > available {
                let mut deficit = used - available;
                let mut frozen = vec![false; count];
                for _ in 0..count {
                    let weight: f32 = (0..count)
                        .filter(|&i| !frozen[i] && sizes[i] > line[i].min)
                        .map(|i| line[i].shrink * sizes[i] as f32)
                        .sum();
                    if weight <= 0.0 || deficit == 0 {
                        break;
                    }
                    let pool = deficit;
                    for i in 0..count {
                        if frozen[i] || sizes[i] <= line[i].min {
                            continue;
                        }
                        let share = (pool as f32 * line[i].shrink * sizes[i] as f32 / weight).ceil()
                            as usize;
                        let cut = share.min(sizes[i] - line[i].min).min(deficit);
                        sizes[i] -= cut;
                        deficit -= cut;
                        if sizes[i] <= line[i].min {
                            frozen[i] = true;
                        }
                    }
                }
                // Last resort for rigid items: trim the widest cells.
                while deficit > 0 {
                    let Some((i, _)) = sizes
                        .iter()
                        .enumerate()
                        .filter(|(_, w)| **w > 1)
                        .max_by_key(|(_, w)| **w)
                    else {
                        break;
                    };
                    sizes[i] -= 1;
                    deficit -= 1;
                }
            }
            let mut leftover = available.saturating_sub(sizes.iter().sum::<usize>() + gaps);
            let mut places: Vec<Place> = line
                .iter()
                .map(|item| Place {
                    halign: None,
                    valign: item.valign,
                })
                .collect();
            // Auto margins absorb free space before `justify-content` sees it.
            let autos: usize = line
                .iter()
                .map(|item| usize::from(item.auto_left) + usize::from(item.auto_right))
                .sum();
            if autos > 0 && leftover > 0 {
                let (share, mut extra) = (leftover / autos, leftover % autos);
                for (index, item) in line.iter().enumerate() {
                    let sides = usize::from(item.auto_left) + usize::from(item.auto_right);
                    if sides == 0 {
                        continue;
                    }
                    let bonus = extra.min(sides);
                    extra -= bonus;
                    sizes[index] += share * sides + bonus;
                    places[index].halign = match (item.auto_left, item.auto_right) {
                        (true, true) => Some(1),
                        (true, false) => Some(2),
                        _ => None,
                    };
                }
                leftover = 0;
            }
            use crate::css::Justify;
            let justify = match (style.reverse, style.justify) {
                (true, Justify::Start) => Justify::End,
                (true, Justify::End) => Justify::Start,
                (_, other) => other,
            };
            let (offset, separator) = match justify {
                Justify::Center => (leftover / 2, gap),
                Justify::End => (leftover, gap),
                Justify::Between if count > 1 => (0, gap + leftover / (count - 1)),
                Justify::Around => (leftover / (2 * count), gap + leftover / count),
                Justify::Evenly => (leftover / (count + 1), gap + leftover / (count + 1)),
                _ => (0, gap),
            };
            if line_index > 0 {
                self.boundary()?;
                for _ in 0..style.row_gap {
                    self.flush()?;
                }
            }
            let cells: Vec<ElementRef<'_>> = children[range.clone()].to_vec();
            self.fill_items.extend(cells.iter().map(|cell| cell.id()));
            let left = self.left;
            self.left += offset;
            let result = self.columns(
                std::iter::once((&cells[..], style)),
                depth,
                sizes,
                &" ".repeat(separator),
                0,
                &places,
            );
            self.left = left;
            self.fill_items
                .truncate(self.fill_items.len() - cells.len());
            result?;
        }
        Ok(())
    }
    /// Consecutive `float` or `inline-flex` siblings (navigation lists, card rows, filter
    /// chips, image strips) sit side by side and wrap like a flex row; everything else flows as usual.
    /// Mixed text and floats (a picture inside a paragraph) is left to inline flow.
    fn float_runs(
        &mut self,
        node: NodeRef<'_, Node>,
        style: &crate::css::Style,
        depth: usize,
    ) -> Result<bool> {
        if node
            .children()
            .any(|child| matches!(child.value(), Node::Text(text) if !text.trim().is_empty()))
        {
            return Ok(false);
        }
        let mut kids: Vec<(ElementRef<'_>, crate::css::Style)> = Vec::new();
        for child in node
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|child| !skips_layout(*child))
        {
            let child_style = self.sheet.style_allowed(
                child,
                style,
                self.policy
                    .inline(child.value().attr("style").unwrap_or(""), false, true, None),
            );
            if child_style.hidden {
                continue;
            }
            if kids.len() == 1024 {
                return Ok(false);
            }
            kids.push((child, child_style));
        }
        let floated = |s: &crate::css::Style| {
            (s.float_side != 0 || s.inline_box && s.block == Some(true))
                && !s.positioned_outside_flow
        };
        let has_run = kids
            .windows(2)
            .any(|pair| floated(&pair[0].1) && floated(&pair[1].1));
        if !has_run {
            return Ok(false);
        }
        let mut index = 0;
        while index < kids.len() {
            if !floated(&kids[index].1) {
                self.walk(*kids[index].0, depth, style)?;
                index += 1;
                continue;
            }
            let end = (index..kids.len())
                .find(|&i| !floated(&kids[i].1))
                .unwrap_or(kids.len());
            let run = &kids[index..end];
            if run.len() == 1 {
                self.walk(*run[0].0, depth, style)?;
            } else {
                let elements: Vec<_> = run.iter().map(|(e, _)| *e).collect();
                let styles: Vec<_> = run.iter().map(|(_, s)| s.clone()).collect();
                let mut row = style.clone();
                row.flex = true;
                row.flex_wrap = true;
                row.column_gap = 0;
                row.align_items = crate::css::Align::Start;
                row.justify = if run.iter().all(|(_, s)| s.float_side == 2) {
                    crate::css::Justify::End
                } else {
                    crate::css::Justify::Start
                };
                self.flex_row(&elements, &styles, &row, depth)?;
            }
            index = end;
        }
        Ok(true)
    }
    fn grid(
        &mut self,
        node: NodeRef<'_, Node>,
        style: &crate::css::Style,
        depth: usize,
    ) -> Result<bool> {
        use crate::css::Track;
        if !style.flex && !style.grid {
            return self.float_runs(node, style, depth);
        }
        if node
            .children()
            .any(|child| matches!(child.value(),Node::Text(text) if !text.trim().is_empty()))
        {
            return Ok(false);
        }
        let mut children: Vec<ElementRef<'_>> = Vec::new();
        let mut child_styles: Vec<crate::css::Style> = Vec::new();
        let mut positioned = Vec::new();
        // Overlays that come before the first in-flow child (a fixed header
        // bar) keep their document position instead of falling to the end.
        let mut leading = Vec::new();
        for child in node
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|child| !skips_layout(*child))
        {
            let child_style = self.sheet.style_allowed(
                child,
                style,
                self.policy
                    .inline(child.value().attr("style").unwrap_or(""), false, true, None),
            );
            if child_style.hidden {
                continue;
            }
            if children.len() + positioned.len() + leading.len() == 1024 {
                return Ok(false);
            }
            if child_style.positioned_outside_flow {
                if children.is_empty() {
                    leading.push(child);
                } else {
                    positioned.push(child);
                }
            } else {
                children.push(child);
                child_styles.push(child_style);
            }
        }
        if children.is_empty() {
            return Ok(false);
        }
        for child in leading {
            self.walk(*child, depth, style)?;
        }
        // `order` and `flex-direction: row-reverse` change visual order only.
        if child_styles.iter().any(|c| c.order != 0) || (style.flex && style.reverse) {
            let mut permutation: Vec<usize> = (0..children.len()).collect();
            permutation.sort_by_key(|&i| child_styles[i].order);
            if style.flex && style.reverse {
                permutation.reverse();
            }
            children = permutation.iter().map(|&i| children[i]).collect();
            child_styles = permutation
                .iter()
                .map(|&i| child_styles[i].clone())
                .collect();
        }
        // `grid-template-areas` + `grid-area`: each named item goes to its area's first row and
        // columns; the items are laid out row by row in that order.
        let mut area_rows: Vec<Option<usize>> = vec![None; children.len()];
        let mut area_cols: Vec<Option<(usize, usize)>> = vec![None; children.len()];
        if !style.flex && !style.grid_areas.is_empty() {
            let mut boxes: std::collections::HashMap<&str, (usize, usize, usize)> =
                std::collections::HashMap::new();
            for (row, names) in style.grid_areas.iter().enumerate() {
                for (column, name) in names.iter().enumerate() {
                    if name != "." {
                        let entry = boxes.entry(name).or_insert((row, column, column));
                        entry.1 = entry.1.min(column);
                        entry.2 = entry.2.max(column);
                    }
                }
            }
            for (index, c) in child_styles.iter().enumerate() {
                if let Some(&(row, first, last)) =
                    c.grid_area.as_deref().and_then(|name| boxes.get(name))
                {
                    area_rows[index] = Some(row);
                    area_cols[index] = Some((first, last));
                }
            }
            if area_rows.iter().any(Option::is_some) {
                let mut order: Vec<usize> = (0..children.len()).collect();
                order.sort_by_key(|&i| {
                    (
                        area_rows[i].unwrap_or(usize::MAX),
                        area_cols[i].map_or(0, |c| c.0),
                    )
                });
                children = order.iter().map(|&i| children[i]).collect();
                child_styles = order.iter().map(|&i| child_styles[i].clone()).collect();
                area_rows = order.iter().map(|&i| area_rows[i]).collect();
                area_cols = order.iter().map(|&i| area_cols[i]).collect();
            }
        }
        if style.flex && style.columns.is_none() {
            self.flex_row(&children, &child_styles, style, depth)?;
            // Keep overlay actions reachable in the terminal without reserving a track.
            for child in positioned {
                self.walk(*child, depth, style)?;
            }
            return Ok(true);
        }
        let area_columns = style.grid_areas.iter().map(Vec::len).max().unwrap_or(0);
        let mut tracks = style.columns.clone().unwrap_or_else(|| {
            let named = if area_rows.iter().any(Option::is_some) {
                area_columns
            } else {
                children.len().min(16)
            };
            vec![Track::Fraction(1); named.max(1)]
        });
        let available = self.width.saturating_sub(self.left).max(1);
        if let [Track::Auto(minimum)] = tracks[..] {
            // auto-fit / auto-fill: as many equal columns as the minimum allows.
            let gap = style.column_gap.min(available / 4);
            let minimum = minimum.resolve(available).max(1);
            let fit = (available + gap) / (minimum + gap);
            tracks = vec![Track::Fraction(1); fit.clamp(1, children.len().min(16))];
        }
        if available < tracks.len() * 8 + style.column_gap * tracks.len().saturating_sub(1) {
            tracks = vec![Track::Fraction(1)];
        }
        let count = tracks.len();
        let gap = style
            .column_gap
            .min(available.saturating_sub(count) / count.max(1));
        let content = available.saturating_sub(gap * (count - 1)).max(count);
        let fixed: usize = tracks
            .iter()
            .map(|t| match t {
                Track::Fixed(n) => n.resolve(content),
                _ => 0,
            })
            .sum();
        let fractions: usize = tracks
            .iter()
            .map(|t| match t {
                Track::Fraction(n) => *n,
                _ => 0,
            })
            .sum();
        let remaining = content.saturating_sub(fixed);
        let mut widths: Vec<_> = tracks
            .iter()
            .map(|t| match t {
                Track::Fixed(n) => n.resolve(content).max(1),
                Track::Fraction(n) => (remaining * n / fractions.max(1)).max(1),
                Track::Auto(_) => 1,
            })
            .collect();
        while widths.iter().sum::<usize>() > content {
            let Some((index, _)) = widths
                .iter()
                .enumerate()
                .filter(|(_, w)| **w > 1)
                .max_by_key(|(_, w)| **w)
            else {
                break;
            };
            widths[index] -= 1;
        }
        // Explicit lines (`grid-column: 2 / -2`) give both the span and the first column.
        let line = |n: i32| -> i64 {
            if n > 0 {
                i64::from(n)
            } else {
                count as i64 + 2 + i64::from(n)
            }
        };
        let (spans, starts): (Vec<usize>, Vec<Option<usize>>) = child_styles
            .iter()
            .enumerate()
            .map(|(index, c)| {
                let start = (c.grid_start != 0).then(|| line(c.grid_start).clamp(1, count as i64));
                let span = if let Some((first, last)) = area_cols[index] {
                    (last - first + 1).clamp(1, count)
                } else if c.grid_start != 0 && c.grid_end != 0 {
                    (line(c.grid_end) - line(c.grid_start)).clamp(1, count as i64) as usize
                } else {
                    c.grid_span.clamp(1, count)
                };
                let start = area_cols[index]
                    .map(|(first, _)| first.min(count - 1))
                    .or(start.map(|s| s as usize - 1));
                (span, start)
            })
            .unzip();
        let places: Vec<Place> = child_styles
            .iter()
            .map(|c| Place {
                halign: None,
                valign: c.align_self.unwrap_or(style.align_items),
            })
            .collect();
        let separator = " ".repeat(gap);
        if spans.iter().all(|&n| n == 1)
            && starts.iter().all(Option::is_none)
            && area_rows.iter().all(Option::is_none)
        {
            let rows = children.chunks(count).map(|row| (row, style));
            self.columns(rows, depth, widths, &separator, style.row_gap, &places)?;
        } else {
            // Auto-placement with spans: an item that does not fit the rest of the
            // row starts the next one, and a spanning item takes the merged width.
            let mut ranges = Vec::new();
            let (mut start, mut used) = (0, 0);
            for (index, &span) in spans.iter().enumerate() {
                // An item pinned to a column at or before the cursor starts a new row.
                let pinned = starts[index].unwrap_or(used);
                let next_area_row = index > 0 && area_rows[index] != area_rows[index - 1];
                if used > 0 && (pinned < used || pinned + span > count || next_area_row) {
                    ranges.push(start..index);
                    start = index;
                    used = 0;
                }
                used = starts[index].unwrap_or(used) + span;
            }
            ranges.push(start..children.len());
            for (row_index, range) in ranges.into_iter().enumerate() {
                let mut row_widths = Vec::new();
                // Columns before the first pinned item stay empty: indent the row by them.
                let mut column = starts[range.start].unwrap_or(0).min(count - 1);
                let skipped = widths[..column].iter().sum::<usize>() + gap * column;
                for index in range.clone() {
                    let span = spans[index].min(count - column);
                    column = starts[index].unwrap_or(column).min(count - 1);
                    let span = span.min(count - column).max(1);
                    row_widths.push(
                        widths[column..column + span].iter().sum::<usize>() + gap * (span - 1),
                    );
                    column += span;
                }
                let (saved_left, saved_width) = (self.left, self.width);
                self.left += skipped;
                self.width = self.width.saturating_sub(skipped).max(1);
                if row_index > 0 {
                    self.boundary()?;
                    for _ in 0..style.row_gap {
                        self.flush()?;
                    }
                }
                self.columns(
                    std::iter::once((&children[range.clone()], style)),
                    depth,
                    row_widths,
                    &separator,
                    0,
                    &places[range],
                )?;
                self.left = saved_left;
                self.width = saved_width;
            }
        }
        // Keep overlay actions reachable in the terminal without reserving a track.
        for child in positioned {
            self.walk(*child, depth, style)?;
        }
        Ok(true)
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
                || !table && !terminal_icon_action && self.grid(node, &style, depth + 1)?)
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
    width: usize,
    sources: crate::css_import::Sources<'_>,
    document_url: &str,
    headers: &[String],
) -> Result<Page> {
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
    let mut sheet = scopes::Sheets::new(width, document, parsed.has_scopes);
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
                        cors: node.value().attr("crossorigin").is_some(),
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
                            use_credentials: false,
                            cors: node.value().attr("crossorigin").is_some(),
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
    if parsed.inline_position || layout.sheet.may_have_fixed() {
        layout.hoist_top_fixed(document)?;
        layout.header_rows = layout.page.lines.len();
    }
    layout.walk(document.tree.root(), 0, &crate::css::Style::default())?;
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

/// Text drawn over an image or gradient (hero banners, photo cards) keeps its designed colour, but
/// a terminal shows no image behind it, so light text lands on the light page and vanishes. Where
/// the colour has almost no contrast against the backdrop the terminal will really show, drop it
/// so the presentation layer picks a readable one.
fn drop_invisible_text_colors(page: &mut Page) {
    // Over the bare page only invisible text is dropped (an author may pick a pale colour on
    // purpose); over an explicit backdrop, which is often an image placeholder, a stricter bar.
    const ON_PAGE: f32 = 1.2;
    const ON_BACKDROP: f32 = 2.0;
    let canvas = page
        .canvas
        .background
        .as_deref()
        .and_then(crate::colors::rgb)
        .unwrap_or((255, 255, 255));
    for run in &mut page.runs {
        let Some(fg) = run.style.color.as_deref().and_then(crate::colors::rgb) else {
            continue;
        };
        let backdrop = run.style.background.as_deref().and_then(crate::colors::rgb);
        let minimum = if backdrop.is_some() {
            ON_BACKDROP
        } else {
            ON_PAGE
        };
        if crate::colors::contrast(fg, backdrop.unwrap_or(canvas)) < minimum {
            run.style.color = None;
        }
    }
}
/// Longest run of empty rows kept as is; taller gaps are tall boxes, ad slots and
/// spacers whose height means nothing in a terminal.
const BLANK_RUN_LIMIT: usize = 4;
/// Rows kept from a longer run.
const BLANK_RUN_KEEP: usize = 2;
/// Shortens long runs of empty rows. A row that anything points at (link, image,
/// video, style run, background or border) is never removed, so every position
/// the page records stays attached to what it was.
fn compact_blank_runs(page: &mut Page) {
    let count = page.lines.len();
    let mut pinned = vec![false; count + 1];
    let mut pin = |line: usize| {
        if let Some(slot) = pinned.get_mut(line) {
            *slot = true;
        }
    };
    for link in &page.links {
        pin(link.line);
    }
    for image in &page.images {
        pin(image.line);
    }
    for video in &page.videos {
        pin(video.line);
    }
    for run in &page.runs {
        pin(run.line);
    }
    for paint in &page.backgrounds {
        (paint.line..paint.line + paint.height.max(1)).for_each(&mut pin);
    }
    for border in &page.borders {
        (border.line..border.line + border.height.max(1)).for_each(&mut pin);
    }
    let mut keep = vec![true; count];
    let mut start = 0;
    while start < count {
        if !page.lines[start].trim().is_empty() || pinned[start] {
            start += 1;
            continue;
        }
        let mut end = start;
        while end < count && page.lines[end].trim().is_empty() && !pinned[end] {
            end += 1;
        }
        if end - start > BLANK_RUN_LIMIT {
            for slot in &mut keep[start + BLANK_RUN_KEEP..end] {
                *slot = false;
            }
        }
        start = end;
    }
    drop_rows(page, &keep);
}
fn action_marker(token: &str) -> bool {
    token
        .strip_suffix(['+', '-'])
        .unwrap_or(token)
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A link marker (`[41]`, optionally behind a bullet) that sits alone on a row while its label
/// starts on the next one (a grid or flex link whose first track is empty) joins that label.
fn join_stranded_markers(page: &mut Page) {
    let count = page.lines.len();
    let mut keep = vec![true; count];
    let marker = |line: &str| {
        let text = line.trim().trim_start_matches('•').trim();
        action_marker(text)
    };
    let column_bound = |page: &Page, line: usize| {
        page.videos.iter().any(|v| v.line == line)
            || page
                .borders
                .iter()
                .any(|b| (b.line..b.line + b.height.max(1)).contains(&line))
    };
    for row in 0..count.saturating_sub(1) {
        if !marker(&page.lines[row]) {
            continue;
        }
        // The label may start a few empty rows down (a card whose first block is an icon).
        let pinned = |page: &Page, line: usize| {
            page.links.iter().any(|l| l.line == line)
                || page.images.iter().any(|i| i.line == line)
                || page.runs.iter().any(|r| r.line == line)
                || column_bound(page, line)
        };
        let mut target = row + 1;
        while target < count.min(row + 9)
            && page.lines[target].trim().is_empty()
            && !pinned(page, target)
        {
            target += 1;
        }
        if target >= count || page.lines[target].trim().is_empty() {
            continue;
        }
        if page.links.iter().filter(|l| l.line == row).count() != 1
            || page.images.iter().any(|i| i.line == target)
            || column_bound(page, row)
            || column_bound(page, target)
        {
            continue;
        }
        let row_next = target;
        let head = page.lines[row].trim().to_owned();
        let next = page.lines[row_next].clone();
        let lead = next.len() - next.trim_start().len();
        let tail = next.trim_start();
        page.lines[row_next] = format!("{head} {tail}");
        // The label moved right of where the marker used to leave it; keep its colours aligned.
        let new_lead = head.len() + 1; // style runs are byte offsets
        let chars_before = lead;
        let remap = |column: usize| {
            if column >= chars_before {
                column - chars_before + new_lead
            } else {
                column.min(new_lead)
            }
        };
        for run in page.runs.iter_mut().filter(|r| r.line == row_next) {
            // The marker now owns the columns before the label.
            run.start = remap(run.start).max(new_lead);
            run.end = remap(run.end);
        }
        let head_lead = page.lines[row].chars().take_while(|c| *c == ' ').count();
        for run in page.runs.iter_mut().filter(|r| r.line == row) {
            run.start = run.start.saturating_sub(head_lead);
            run.end = run.end.saturating_sub(head_lead).min(head.len());
            run.line = row_next;
        }
        for image in page.images.iter_mut().filter(|i| i.line == row) {
            image.line = row_next;
        }
        for link in page.links.iter_mut().filter(|l| l.line == row) {
            link.line = row_next;
        }
        keep[row] = false;
    }
    // A run that only covered the indentation the marker now occupies collapses to nothing.
    page.runs.retain(|run| run.start < run.end);
    page.runs.sort_by_key(|run| (run.line, run.start));
    drop_rows(page, &keep);
}
fn drop_rows(page: &mut Page, keep: &[bool]) {
    let count = page.lines.len();
    if keep.iter().all(|k| *k) {
        return;
    }
    // kept_before[i]: how many rows before row i survive.
    let mut kept_before = Vec::with_capacity(count + 1);
    let mut total = 0;
    for &k in keep {
        kept_before.push(total);
        total += usize::from(k);
    }
    kept_before.push(total);
    let at = |line: usize| kept_before[line.min(count)];
    let mut index = 0;
    page.lines.retain(|_| {
        index += 1;
        keep[index - 1]
    });
    for link in &mut page.links {
        link.line = at(link.line);
    }
    for image in &mut page.images {
        image.line = at(image.line);
    }
    for video in &mut page.videos {
        video.line = at(video.line);
    }
    for run in &mut page.runs {
        run.line = at(run.line);
    }
    for paint in &mut page.backgrounds {
        let end = at(paint.line + paint.height);
        paint.line = at(paint.line);
        paint.height = end - paint.line;
    }
    for border in &mut page.borders {
        let end = at(border.line + border.height);
        border.line = at(border.line);
        border.height = end - border.line;
    }
    page.backgrounds.retain(|paint| paint.height > 0);
    page.borders.retain(|border| border.height > 0);
    page.dock = page.dock.map(at).filter(|start| *start < page.lines.len());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_tokens_break_after_separators_and_keep_their_link_marker_on_the_row() {
        let narrow = "<div style=\"width:120px\"><a href=\"/x\">Azure/azure-sdk-for-go</a></div>";
        let text = render(narrow.as_bytes(), 80).unwrap().text();
        let rows: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        assert!(
            rows[0].starts_with("[1]") && rows[0].contains("Azure/"),
            "{text}"
        );
        assert!(
            text.contains("sdk-for-go") && !text.contains("sdk-fo\n"),
            "{text}"
        );
        // Nothing but a plain word: still moves whole to the next row rather than being cut.
        let plain = "<div style=\"width:100px\">go to <b>Documentation</b></div>";
        let text = render(plain.as_bytes(), 80).unwrap().text();
        assert!(text.contains("Documentation"), "{text}");
        // A URL wider than the page breaks after a slash, not inside a path segment.
        let url = "<p>https://example.test/some/very/long/path/segment/that/goes/on/and/on/forever/and/ever/index.html</p>";
        let text = render(url.as_bytes(), 40).unwrap().text();
        for row in text.lines() {
            assert!(row.chars().count() <= 40, "{row}");
        }
        assert!(text.lines().next().unwrap().ends_with('/'), "{text}");
        assert_eq!(break_pieces("a/b--c.d"), ["a/", "b--", "c.", "d"]);
        assert_eq!(break_pieces("trailing/"), ["trailing/"]);
        assert!(!has_break_point("plain") && !has_break_point("end/") && has_break_point("a-b"));
    }

    #[test]
    fn replaced_elements_do_not_pad_their_box_out_to_the_css_height() {
        let tall = "<style>img{display:block;height:150px;width:100%}</style><p>before</p>\
            <img src=\"/a.png\" alt=\"thumb\"><img src=\"/b.png\" alt=\"other\"><p>after</p>";
        let page = render(tall.as_bytes(), 80).unwrap();
        let rows = page.text().lines().count();
        assert!(rows <= 10, "{rows} rows:\n{}", page.text());
        // A text block keeps the height it asks for, within the existing cap.
        let boxed = "<style>div{height:96px}</style><p>before</p><div>text</div><p>after</p>";
        let rows = render(boxed.as_bytes(), 80).unwrap().text().lines().count();
        assert!(rows >= 6, "{rows}");
    }
    #[test]
    fn an_empty_icon_anchor_repeating_the_previous_link_gets_no_marker_of_its_own() {
        let html = "<figure><a href=\"/file\" title=\"Play video\"><span></span></a>\
            <a href=\"/file\"></a><figcaption>caption text</figcaption></figure>";
        let page = render(html.as_bytes(), 80).unwrap();
        assert_eq!(page.links.len(), 1, "{:?}", page.text());
        assert!(!page.text().contains("[2]"), "{}", page.text());
        // Text that repeats the destination is painted without a second number.
        let page = render(b"<a href=\"/a\">go</a> <a href=\"/a\">again</a>", 80).unwrap();
        assert_eq!(page.text().trim(), "[1]go again");
        // A different destination, a name, or a described image keeps its own marker.
        for other in [
            "<a href=\"/a\">go</a><a href=\"/b\"></a>",
            "<a href=\"/a\">go</a><a href=\"/a\" title=\"Enlarge\"></a>",
            "<a href=\"#\">go</a><a href=\"#\">again</a>",
            "<a href=\"/a\">go</a><a href=\"/a\"><img src=\"/i.png\" alt=\"pic\"></a>",
        ] {
            let page = render(other.as_bytes(), 80).unwrap();
            assert_eq!(page.links.len(), 2, "{other}: {:?}", page.text());
        }
        // Far away on the page the empty link is not a duplicate of the earlier one.
        let far = format!(
            "<a href=\"/a\">go</a>{}<a href=\"/a\"></a>",
            "<p>filler line</p>".repeat(8)
        );
        assert_eq!(render(far.as_bytes(), 80).unwrap().links.len(), 2);
    }
    #[test]
    fn a_search_result_is_numbered_once_and_its_logo_is_not_named_from_the_address() {
        let html = "<div><h2><a href=\"/l/?u=1\">Rust Language</a></h2>\
            <div><span><a href=\"/l/?u=1\"><img src=i alt=\"\"></a></span> \
            <a href=\"/l/?u=1\">rust-lang.org</a></div>\
            <a href=\"/l/?u=1\">A language for everyone.</a></div>\
            <div><span><a href=\"/l/?u=2\"><img src=i alt=\"\"></a></span>\
            <a href=\"/l/?u=2\">Second</a></div>";
        let page = render(html.as_bytes(), 80).unwrap();
        assert_eq!(page.links.len(), 2, "{}", page.text());
        assert!(page.text().contains("[1]Rust Language"), "{}", page.text());
        assert!(page.text().contains("[2]Second"), "{}", page.text());
        assert!(page.text().contains("rust-lang.org"));
        assert!(!page.text().contains(" l "), "{}", page.text());
    }
    #[test]
    fn an_action_and_a_plain_link_to_the_same_url_are_both_reachable() {
        for attribute in ["onclick='return false'", "data-metis-click", "download"] {
            let action = format!("<a href='/file' {attribute}><img alt='' src='i'></a>");
            let plain = "<a href='/file'>Open file</a>";
            for pair in [format!("{action}{plain}"), format!("{plain}{action}")] {
                let page = render(format!("<div>{pair}</div>").as_bytes(), 80).unwrap();
                assert_eq!(page.links.len(), 2, "{pair}: {}", page.text());
            }
        }
    }
    #[test]
    fn a_list_of_links_to_one_address_keeps_every_number() {
        let items = (0..6)
            .map(|n| format!("<li><a href='/donate'>Sponsor {n}</a></li>"))
            .collect::<String>();
        let page = render(format!("<ul>{items}</ul>").as_bytes(), 80).unwrap();
        assert_eq!(page.links.len(), 6, "{}", page.text());
    }
    #[test]
    fn closed_selects_show_only_their_current_choice() {
        let show = |html: &str| render(html.as_bytes(), 80).unwrap().text();
        let html = "<select><option>All regions</option><option>Austria</option></select>";
        assert_eq!(show(html).trim(), "[All regions ▾]");
        let html = "<select><option>A</option><option selected>B</option></select>";
        assert_eq!(show(html).trim(), "[B ▾]");
        let html = "<select multiple><option selected>A</option><option>B</option>\
            <option selected>C</option></select>";
        assert_eq!(show(html).trim(), "[A, C ▾]");
        assert_eq!(show("<select></select>").trim(), "[ ▾]");
    }
    #[test]
    fn module_preload_hints_never_crowd_out_stylesheets_and_scripts() {
        let mut html = String::new();
        for n in 0..40 {
            html.push_str(&format!("<link rel=modulepreload href=\"/m{n}.js\">"));
        }
        for n in 0..3 {
            html.push_str(&format!("<link rel=stylesheet href=\"/s{n}.css\">"));
        }
        html.push_str("<script src=\"/app.js\"></script><p>x</p>");
        let page = render_resources(html.as_bytes(), 80, &Default::default()).unwrap();
        let targets: Vec<&str> = page.resources.iter().map(|r| r.target.as_str()).collect();
        for needed in ["/s0.css", "/s1.css", "/s2.css", "/app.js"] {
            assert!(
                targets.contains(&needed),
                "{needed} missing from {targets:?}"
            );
        }
        assert!(targets.len() <= 32, "{}", targets.len());
        assert!(
            targets.iter().any(|t| t.starts_with("/m")),
            "hints should fill spare slots"
        );
    }

    #[test]
    fn visibility_preserves_cells_and_allows_visible_descendants() {
        let page=render("<div>A<span style='visibility:hidden'>界é👨‍👩‍👧‍👦<b>secret</b><em style='visibility:visible'>shown</em></span>Z</div>".as_bytes(),80).unwrap();
        assert_eq!(page.lines, vec![format!("A{}shownZ", " ".repeat(11))]);
        assert!(!page.text().contains("secret"));
        let hidden=render(b"<div style='visibility:hidden;display:none'><b style='visibility:visible'>no escape</b></div><p>after</p>",80).unwrap();
        assert_eq!(hidden.text(), "after");
        let hidden_pre = render(
            "<pre style='visibility:hidden'>界\té\n🦀</pre><p>after</p>".as_bytes(),
            80,
        )
        .unwrap();
        assert_eq!(hidden_pre.lines, vec!["     ", "  ", "after"]);
    }
    #[test]
    fn terminal_numbered_icon_label_can_use_more_cells_than_the_css_icon() {
        let html = r#"
          <header style="display:flex">
            <div>UCTalent</div>
            <div>
              <button style="display:inline-flex;box-sizing:border-box;width:40px;height:40px;padding:12px"
                      data-metis-node-id="1" aria-label="Menu tài khoản"><svg><path d="M0 0"/></svg></button>
            </div>
          </header>
        "#;
        let page = render(html.as_bytes(), 80).unwrap();
        assert_eq!(page.links.len(), 1);
        assert!(
            page.lines[page.links[0].line].contains("[1] Menu tài khoản"),
            "{}",
            page.text()
        );
    }

    #[test]
    fn labelled_icon_actions_render_a_fallback_when_children_paint_no_text() {
        let html = br#"
            <a href="/settings" aria-label="Open settings"><svg><path d="M0 0"/></svg></a>
            <button data-metis-node-id="1" title="Toggle menu"><span style="display:none">Hidden</span></button>
            <a href="/help" aria-label="Alternative help label">Help</a>
            <a href="/invisible" style="visibility:hidden" aria-label="Secret"></a>
        "#;
        let page = render(html, 100).unwrap();
        let text = page.text();
        assert!(text.contains("[1] Open settings"), "{text}");
        assert!(text.contains("[2] Toggle menu"), "{text}");
        assert!(text.contains("Help"), "{text}");
        assert!(
            !text.contains("Alternative help label") && !text.contains("Secret"),
            "{text}"
        );
        assert_eq!(page.links.len(), 3);
    }

    #[test]
    fn invisible_boxes_keep_geometry_without_links_media_or_paint() {
        let page=render(b"<div style='visibility:hidden;border:solid red;background:blue;padding:1ch'><a href='/secret'>secret</a><img src='/secret.png' alt='hidden'><video src='/secret.webm'>hidden</video><button data-metis-node-id='1'>hidden</button><div style='visibility:visible;color:lime;border:solid green'>visible</div></div><a href='/public'>public</a>",80).unwrap();
        assert_eq!(page.links.len(), 1);
        assert_eq!(page.links[0].target, "/public");
        assert!(page.images.is_empty() && page.videos.is_empty());
        assert_eq!(page.borders.len(), 1);
        assert!(
            page.text().contains("visible")
                && !page.text().contains("secret")
                && !page.text().contains("hidden")
        );
        assert!(page
            .runs
            .iter()
            .all(|run| run.style.color.as_deref() != Some("red")));
        page.validate().unwrap();
    }
    #[test]
    fn visibility_cascade_invalid_values_inheritance_and_variables() {
        let page=render(b"<style>.hidden {visibility:hidden} .child{visibility:visible} .hidden{visibility:invalid}</style><div class='hidden' style='--mode:visible'>secret<span class='child'>shown</span><i style='visibility:initial'>initial</i><b style='visibility:unset'>secret</b><em style='visibility:var(--mode)'>variable</em></div>",80).unwrap();
        assert!(page.text().contains("showninitial") && page.text().contains("variable"));
        assert!(!page.text().contains("secret"));
    }
    #[test]
    fn border_boxes_reserve_cells_outside_padding_and_exclude_margins() {
        let page=render("<div style='border:1ch solid currentColor;color:lime;background:red;margin:1ch;padding:1ch;width:12ch'><div style='background:blue'>日本語</div></div>".as_bytes(),40).unwrap();
        assert_eq!(page.borders.len(), 1, "borders are not inherited");
        let border = &page.borders[0];
        assert_eq!(
            (border.line, border.column, border.width, border.height),
            (1, 1, 16, 5)
        );
        assert!(border
            .sides
            .iter()
            .all(|side| side.cells() == 1 && side.color.as_deref() == Some("lime")));
        assert_eq!(page.lines[3], "   日本語");
        assert_eq!(
            (
                page.backgrounds[0].line,
                page.backgrounds[0].column,
                page.backgrounds[0].width,
                page.backgrounds[0].height
            ),
            (1, 1, 16, 5)
        );
        let clipped = render(
            b"<div style='margin:120ch;padding:120ch;border:120ch double red'>x</div>",
            10,
        )
        .unwrap();
        // Borders and at least one content cell take priority; the remaining
        // three cells accommodate the clamped left margin inside this viewport.
        assert_eq!(
            (clipped.borders[0].column, clipped.borders[0].width),
            (3, 7)
        );
        assert_eq!(clipped.borders[0].column + clipped.borders[0].width, 10);
        assert!(clipped.lines.iter().any(|line| line.contains('x')));
        assert!(clipped.borders[0]
            .sides
            .iter()
            .all(|side| side.cells() <= 3));
    }
    #[test]
    fn border_boxes_remap_through_columns_and_untrusted_paints_are_bounded() {
        let mut page=render(b"<main style='display:grid;grid-template-columns:1fr 1fr;gap:2ch'><div style='border:solid red'>left</div><div style='border:double blue'>right</div></main>",42).unwrap();
        assert_eq!(page.borders.len(), 2);
        assert_eq!(
            (
                page.borders[0].line,
                page.borders[0].column,
                page.borders[0].width
            ),
            (0, 0, 20)
        );
        assert_eq!(
            (
                page.borders[1].line,
                page.borders[1].column,
                page.borders[1].width
            ),
            (0, 22, 20)
        );
        let valid = page.borders[1].clone();
        page.borders[1].sides[0].width = usize::MAX;
        assert!(page.validate().is_err());
        page.borders[1] = valid.clone();
        page.borders[1].column = usize::MAX;
        assert!(page.validate().is_err());
        page.borders[1] = valid.clone();
        page.borders[1].height = usize::MAX;
        assert!(page.validate().is_err());
        page.borders[1] = valid.clone();
        page.borders[1].sides[0].color = Some("red\x1b]52;unsafe".into());
        assert!(page.validate().is_err());
        page.borders[1] = valid.clone();
        page.borders[1].width = MAX_OUTPUT;
        assert!(
            page.validate().is_err(),
            "paint work must be bounded, not only coordinates"
        );
        page.borders[1] = valid;
        page.validate().unwrap();
        let table=render(b"<table><tr><td style='border:solid red'>a</td><td style='border:solid blue'>b</td></tr></table>",40).unwrap();
        assert_eq!(table.borders.len(), 2);
        assert!(table.borders[1].column > table.borders[0].column + table.borders[0].width);
        assert_eq!(table.borders[0].line, table.borders[1].line);
        let denied = render_with_policy(
            b"<div style='border:solid red'>visible</div>",
            40,
            &Default::default(),
            "https://fixture.invalid/",
            &["style-src 'none'".into()],
        )
        .unwrap();
        assert!(denied.borders.is_empty());
    }
    #[test]
    fn video_sources_remap_through_columns_and_validate() {
        let html=b"<main style='display:grid;grid-template-columns:1fr 1fr'><div><video src='/first.webm' title='WebM'><source src='/ignored.mp4'></video></div><table><tr><td><video title='MP4'><source src='/second.mp4'><source src='/third.webm'></video></td></tr></table></main><video src='/hidden.webm' hidden></video><video src='/trailing.mp4' title='   '></video>";
        for width in [12, 80] {
            let mut page = render(html, width).unwrap();
            page.validate().unwrap();
            assert_eq!(page.videos.len(), 4);
            assert_eq!(page.videos[0].target, "/first.webm");
            assert_eq!(page.videos[1].target, "/second.mp4");
            for video in &page.videos[..3] {
                assert!(
                    page.lines[video.line].contains(&video.label),
                    "{}",
                    page.text()
                );
            }
            page.videos[0].line = usize::MAX;
            assert!(page.validate().is_err());
        }
    }
    #[test]
    fn video_source_candidates_skip_incompatible_type_hints() {
        let page = render(
            b"<video><source src='/manifest' type='application/dash+xml'><source src='/audio' type='audio/ogg'><source src='/movie' type='Video/WebM; codecs=vp8'><source src='/ogg' type='application/ogg'><source src='/unknown'></video>",
            80,
        )
        .unwrap();
        assert_eq!(
            page.videos
                .iter()
                .map(|video| video.target.as_str())
                .collect::<Vec<_>>(),
            ["/movie", "/ogg", "/unknown"]
        );
    }
    #[test]
    fn block_backgrounds_cover_padding_and_layer_children_inside_margins() {
        let page=render("<div style='background:red;margin:1ch;padding:1ch 2ch;width:12ch'><div style='background:blue'>日本語</div></div>".as_bytes(),40).unwrap();
        page.validate().unwrap();
        assert_eq!(page.backgrounds.len(), 2);
        let outer = &page.backgrounds[0];
        let inner = &page.backgrounds[1];
        assert_eq!(
            (outer.line, outer.column, outer.width, outer.height),
            (1, 1, 16, 3)
        );
        assert_eq!(
            (inner.line, inner.column, inner.width, inner.height),
            (2, 3, 12, 1)
        );
        assert_eq!(outer.color, "#ff0000");
        assert_eq!(inner.color, "#0000ff");
        assert!(
            page.lines[outer.line].is_empty(),
            "padding paints even without text"
        );
        assert!(page.lines[inner.line].contains("日本語"));
    }
    #[test]
    fn block_auto_margins_align_the_outer_box_without_clipping_text() {
        let html = b"<section style='max-width:14ch;margin:0 auto;background:red;padding:0 2ch'>Centered</section>
            <section style='width:50%;margin-left:auto;background:blue'>Right</section>
            <section style='width:70ch;margin:0 auto;background:green'>Full width</section>";
        for viewport in [20, 40] {
            let page = render(html, viewport).unwrap();
            page.validate().unwrap();
            let positions: Vec<_> = page
                .backgrounds
                .iter()
                .map(|b| (b.column, b.width))
                .collect();
            assert_eq!(
                positions,
                [
                    ((viewport - 18) / 2, 18),
                    (viewport / 2, viewport / 2),
                    (0, viewport)
                ]
            );
            assert!(page.text().contains("Centered") && page.text().contains("Right"));
        }
    }
    #[test]
    fn block_box_sizing_resolves_percentages_before_padding_and_borders() {
        let html = b"<style>
            section { width:50%; height:6ch; padding:1ch 2ch; border:1ch solid red }
            .border { box-sizing:border-box; box-sizing:invalid }
            </style>
            <section class=border>Border box</section>
            <section>Content box</section>
            <section class=border style='width:1ch;min-width:12ch'>Minimum</section>
            <section class=border style='max-width:12ch'>Maximum</section>
            <section class=border style='width:1ch'>A</section>";
        for viewport in [40, 80] {
            let page = render(html, viewport).unwrap();
            page.validate().unwrap();
            let sizes: Vec<_> = page.borders.iter().map(|b| (b.width, b.height)).collect();
            assert_eq!(
                sizes,
                [
                    (viewport / 2, 6),
                    (viewport / 2 + 6, 10),
                    (12, 6),
                    (12, 6),
                    (7, 6)
                ]
            );
            assert!(page.text().contains("A"));
        }
    }
    #[test]
    fn column_backgrounds_remap_and_hostile_rectangles_fail_validation() {
        let mut page=render(b"<main style='display:grid;grid-template-columns:10ch 1fr;gap:2ch;background:#fff'><div style='background:red'>Left</div><div style='background:blue'>Right</div></main>",40).unwrap();
        page.validate().unwrap();
        assert_eq!(page.backgrounds.len(), 3);
        assert_eq!(page.backgrounds[2].column, 12);
        assert_eq!(page.backgrounds[2].width, 28);
        let valid = page.backgrounds[2].clone();
        page.backgrounds[2].height = usize::MAX;
        assert!(page.validate().is_err());
        page.backgrounds[2] = valid.clone();
        page.backgrounds[2].column = usize::MAX;
        assert!(page.validate().is_err());
        page.backgrounds[2] = valid.clone();
        page.backgrounds[2].color = "red\x1b]52;c;unsafe".into();
        assert!(page.validate().is_err());
        page.backgrounds[2] = valid;
        page.validate().unwrap();
    }
    #[test]
    fn media_rules_and_link_media_reflow_at_viewport_width() {
        let html=b"<style>/* heading */ .wide{display:none} @supports (bad:value){p{display:none}} @media screen and (min-width:640px){@media (max-width:1200px){.wide{display:block;color:/*tone*/red}}} @media print{p{display:none}}</style><style media='print'>p{display:none}</style><link rel=stylesheet href='/wide.css' media='(min-width:640px)'><p class=wide>Wide only</p><p class=always>Always visible</p>";
        let resources = std::collections::BTreeMap::from([(
            "/wide.css".into(),
            ".always{font-weight:bold}".into(),
        )]);
        let wide = render_resources(html, 100, &resources).unwrap();
        let narrow = render_resources(html, 60, &resources).unwrap();
        assert!(wide.text().contains("Wide only"));
        assert!(wide
            .runs
            .iter()
            .any(|r| r.style.color.as_deref() == Some("red")));
        assert!(wide.runs.iter().any(|r| r.style.bold));
        assert!(!narrow.text().contains("Wide only"));
        assert!(!narrow.runs.iter().any(|r| r.style.bold));
        assert!(narrow.text().contains("Always visible"));
        assert_eq!(
            narrow.resources.len(),
            1,
            "retain stylesheet reference so future resize can use cached bytes"
        );
        wide.validate().unwrap();
        narrow.validate().unwrap();
    }
    #[test]
    fn images_remap_through_columns_and_trailing_images_remain_valid() {
        let html = b"<div style='display:grid;grid-template-columns:1fr 1fr'><div><p>Above</p><img src='/left.png' alt='Left image'></div><table><tr><td><img src='/right.png' alt='Right image'></td></tr></table></div><img src='/hidden.png' hidden><img src='/trailing.png'>";
        for width in [12, 60] {
            let page = render(html, width).unwrap();
            page.validate().unwrap();
            assert_eq!(page.images.len(), 3);
            for image in &page.images[..2] {
                assert!(
                    page.lines[image.line].contains(&image.label),
                    "{}",
                    page.text()
                );
            }
            assert_eq!(page.images[2].target, "/trailing.png");
        }
    }
    #[test]
    fn root_background_paints_the_canvas_even_when_the_body_sets_none() {
        // YouTube's dark theme: html[dark]{background-color:#0f0f0f!important}
        let page = render(
            b"<style>html[dark]{background-color:#0f0f0f!important}body{color:#fff}</style><html dark><body>Visible</body></html>",
            40,
        )
        .unwrap();
        assert_eq!(page.canvas.background.as_deref(), Some("#0f0f0f"));
        assert_eq!(page.canvas.color.as_deref(), Some("#fff"));
        let body_only = render(b"<style>body{background:#123456}</style><p>x</p>", 40).unwrap();
        assert_eq!(body_only.canvas.background.as_deref(), Some("#123456"));
        let both = render(
            b"<style>html{background:#111}body{background:#222}</style><p>x</p>",
            40,
        )
        .unwrap();
        assert_eq!(both.canvas.background.as_deref(), Some("#111"));
    }
    #[test]
    fn responsive_columns_keep_unicode_links_and_canvas_colors() {
        let html = "<style>body{background:#fff;color:rgb(32,33,36)}.layout{display:grid;grid-template-columns:12ch 1fr;gap:1ch 2ch}</style><main class=layout><aside><h2>目录</h2><a href='/next'>日本語</a></aside><article style='color:rebeccapurple'>Tiếng Việt 😀</article><div>Row two</div><div>Second column</div></main>";
        let wide = render(html.as_bytes(), 60).unwrap();
        assert_eq!(wide.canvas.background.as_deref(), Some("#fff"));
        assert!(
            wide.lines
                .iter()
                .any(|line| line.contains("目录") && line.contains("Tiếng Việt")),
            "{}",
            wide.text()
        );
        assert!(wide
            .lines
            .iter()
            .any(|line| line.contains("Row two") && line.contains("Second column")));
        assert!(wide.lines[wide.links[0].line].contains("日本語"));
        assert!(wide
            .runs
            .iter()
            .any(|run| run.style.color.as_deref() == Some("rebeccapurple")));
        wide.validate().unwrap();
        let narrow = render(html.as_bytes(), 12).unwrap();
        assert!(narrow
            .lines
            .iter()
            .all(|line| UnicodeWidthStr::width(line.as_str()) <= 12));
        assert!(narrow.text().contains("目录"));
        narrow.validate().unwrap();
    }
    #[test]
    fn fixed_header_before_content_stays_first_in_every_container_kind() {
        for parent in [
            "<div>",
            "<x-app>",
            "<x-app style='display:block'>",
            "<div style='display:flex'>",
            "<div style='display:grid'>",
        ] {
            let html = format!(
                "<style>x-mast{{position:fixed;top:0;width:100%}}</style>{parent}<x-mast>HEADER</x-mast><x-page><p>CONTENT</p></x-page></body>"
            );
            let page = render(html.as_bytes(), 40).unwrap();
            let text = page.text();
            assert!(
                text.find("HEADER").unwrap() < text.find("CONTENT").unwrap(),
                "{parent}: {text:?}"
            );
        }
    }
    #[test]
    fn list_style_none_drops_markers_and_pixel_gutters_round_to_rows() {
        let html =
            "<style>ul.nav{list-style:none;padding:0}ul.nav li a{display:block;padding:16.5px 0}\
            ol.kept{list-style:disc}ul.type{list-style-type:none}</style>\
            <ul class=nav><li><a href='/a'>First</a></li><li><a href='/b'>Second</a></li></ul>\
            <ul><li>Plain item</li></ul><ul class=type><li>Typed</li></ul>";
        let text = render(html.as_bytes(), 60).unwrap().text();
        let line = |needle: &str| {
            text.lines()
                .find(|l| l.contains(needle))
                .unwrap()
                .to_owned()
        };
        assert!(!line("First").contains('\u{2022}'), "{text}");
        assert!(!line("Typed").contains('\u{2022}'), "{text}");
        assert!(line("Plain item").contains('\u{2022}'), "{text}");
        // 16.5px of padding is one row above and below, not two.
        let first = text.lines().position(|l| l.contains("First")).unwrap();
        let second = text.lines().position(|l| l.contains("Second")).unwrap();
        assert_eq!(second - first, 3, "{text}");
    }
    #[test]
    fn large_sheets_index_rules_and_visually_hidden_text_stays_readable() {
        // A 300 KB sheet used to be dropped whole; rules past the first
        // two thousand were ignored. The dropdown rule below sits after both.
        let mut css = String::new();
        for i in 0..6000 {
            css.push_str(&format!(
                ".pad{i}{{color:#123456}}.pad{i} a:hover{{color:red}}\n"
            ));
        }
        css.push_str(
            ".menu .drop{visibility:hidden}.menu:not(.open) > .drop{display:none}\
            .sm\\:x{display:none}.vh{position:absolute;width:1px;height:1px;overflow:hidden}",
        );
        let html = format!(
            "<style>{css}</style><div class=menu><button>Products</button>\
             <div class=drop><a href='/d'>HIDDEN DROPDOWN</a></div></div>\
             <p class='sm:x'>ESCAPED HIDDEN</p><span class=vh>Navigation Menu</span>"
        );
        assert!(html.len() > 200_000);
        let text = render(html.as_bytes(), 60).unwrap().text();
        assert!(text.contains("Products"), "{text}");
        assert!(!text.contains("HIDDEN DROPDOWN"), "{text}");
        assert!(!text.contains("ESCAPED HIDDEN"), "{text}");
        assert!(
            text.lines().any(|l| l.contains("Navigation Menu")),
            "visually hidden text must not wrap per character: {text}"
        );
    }
    #[test]
    fn layer_and_supports_blocks_apply_and_unlayered_rules_win() {
        let html = "<style>\
            @layer reset, base;\
            @layer base{.tip{display:none}.t{color:red}p{margin:0}}\
            @layer base{#hl.t{color:blue}}\
            .t{color:green}\
            @supports (display:grid){.grid{display:none}}\
            @supports not (display:grid){.fallback{display:none}}\
            @supports not ((-webkit-mask-image:none) or (mask-image:none)){.nomask{display:none}}\
            </style>\
            <p class=tip>TIP</p><p class=grid>GRID</p><p class=fallback>FALLBACK</p>\
            <p class=nomask>NOMASK</p><p id=hl class=t>COLORED</p>";
        let page = render(html.as_bytes(), 60).unwrap();
        let text = page.text();
        assert!(!text.contains("TIP"), "{text}");
        assert!(!text.contains("GRID"), "{text}");
        assert!(
            text.contains("FALLBACK") && text.contains("NOMASK"),
            "{text}"
        );
        // The unlayered `.t{color:green}` beats the layered `#hl.t{color:blue}`.
        let styled = crate::css::Sheet::new(60);
        let mut sheet = styled;
        sheet.add("@layer base{#a{color:blue}}.t{color:green}");
        let doc = scraper::Html::parse_fragment("<p id=a class=t>x</p>");
        let el = doc
            .select(&scraper::Selector::parse("p").unwrap())
            .next()
            .unwrap();
        let style = sheet.style(el, &crate::css::Style::default());
        assert_eq!(style.color.as_deref(), Some("green"));
    }
    #[test]
    fn closed_dropdowns_and_popovers_take_no_rows_and_ratio_boxes_stay() {
        let html = "<style>.dd{position:absolute;visibility:hidden;opacity:0;height:0;overflow:hidden}\
            .clip{height:0;overflow:hidden}.ratio{height:0;overflow:hidden;padding-bottom:56%}\
            .tip{display:none}.tip[popover].open{display:block}</style>\
            <p>TOP</p><div class=dd><ul><li><a href='/m'>MENU ITEM</a></li></ul></div>\
            <div class=clip>CLIPPED</div><div class=ratio><a href='/v'>RATIO CHILD</a></div>\
            <span popover>POPOVER</span><dialog>CLOSED DIALOG</dialog><dialog open>OPEN DIALOG</dialog><p>BOTTOM</p>";
        let text = render(html.as_bytes(), 60).unwrap().text();
        for gone in ["MENU ITEM", "CLIPPED", "POPOVER", "CLOSED DIALOG"] {
            assert!(!text.contains(gone), "{gone}: {text}");
        }
        for kept in ["RATIO CHILD", "OPEN DIALOG"] {
            assert!(text.contains(kept), "{kept}: {text}");
        }
        let top = text.lines().position(|l| l.contains("TOP")).unwrap();
        let ratio = text
            .lines()
            .position(|l| l.contains("RATIO CHILD"))
            .unwrap();
        assert!(
            ratio - top <= 3,
            "no blank rows for the closed dropdown: {text}"
        );
    }
    #[test]
    fn layout_tables_give_long_titles_the_spare_width_and_accept_empty_spacer_spans() {
        let html = "<table border=0><tr><td align=right>1.</td><td><a href='/v'>vote</a></td>\
            <td><a href='/x'>A very long story title that runs well past the old forty cell column cap by a lot of words</a></td></tr>\
            <tr><td colspan=2></td><td>155 points by someone</td></tr></table>";
        let text = render(html.as_bytes(), 110).unwrap().text();
        let line = text.lines().find(|l| l.contains("A very long")).unwrap();
        assert!(
            line.contains("well past the old forty"),
            "title must not wrap at 40 cells: {text}"
        );
        assert!(!line.contains(" | "), "border=0 is a layout table: {text}");
        let points = text.lines().find(|l| l.contains("155 points")).unwrap();
        // The empty `colspan=2` spacer keeps the points under the title column.
        assert_eq!(points.find("155"), line.find("[2]"), "{text}");
    }
    #[test]
    fn flex_length_shorthand_grows_alt_text_stays_whole_and_hidden_duplicates_go() {
        let html = "<style>.row{display:flex;flex-wrap:wrap;column-gap:16px}.title{flex:300px;min-width:0}\
            .av{width:24px;height:24px;flex-shrink:0}\
            .vh:not(:focus):not(:active){position:absolute;width:1px;height:1px;overflow:hidden}</style>\
            <div class=row><div class=title><div style='display:flex'>\
            <img class=av alt='rust-lang' src='https://a.example/x.png' width=24 height=24>\
            <span>Public</span></div></div>\
            <div><a href='/f'>Fork <span class=vh>(16.7k)</span></a>\
            <a href='/s'><span class=vh>Sign in</span></a></div></div>";
        let text = render(html.as_bytes(), 100).unwrap().text();
        assert!(
            text.contains("rust-lang"),
            "alt text must not wrap per letter: {text}"
        );
        assert!(
            !text.contains("(16.7k)"),
            "duplicate spoken text is dropped: {text}"
        );
        assert!(
            text.contains("Sign in"),
            "a lone visually hidden label stays: {text}"
        );
        assert_eq!(crate::css::flex_grow_for_test("300px"), Some(1.0));
    }
    #[test]
    fn flex_buttons_keep_their_marker_on_the_label_line() {
        let html = "<style>.b{display:inline-flex;padding:4px 12px}.c{display:flex}</style>\
            <a class=b href='/a'><span class=c><span>Notifications</span></span></a> \
            <a class=b href='/s'><span class=c>Sponsor</span></a>";
        let text = render(html.as_bytes(), 80).unwrap().text();
        assert!(text.contains("[1]Notifications"), "{text}");
        assert!(text.contains("[2]Sponsor"), "{text}");
        assert_eq!(
            text.lines().filter(|l| !l.trim().is_empty()).count(),
            1,
            "{text}"
        );
    }
    #[test]
    fn floated_siblings_form_a_row_and_empty_boxes_and_markers_stay_compact() {
        let html = "<style>.f{float:left;width:33%}.slot{padding:48px 0;margin:2em 0}\
            .w{width:24px}.vote{float:left;width:30px}</style>\
            <ul><li class=f><a href='/a'>Alpha</a></li><li class=f><a href='/b'>Beta</a></li>\
            <li class=f><a href='/c'>Gamma</a></li></ul>\
            <p>Before</p><div class=slot></div><div class=slot><div class=slot></div></div><p>After</p>\
            <a href='/m'><div>Block label</div></a>\
            <div class=w>Lobsters wide word</div>\
            <div class=vote><a href='/v'>63</a></div>";
        let text = render(html.as_bytes(), 90).unwrap().text();
        let row = text.lines().find(|l| l.contains("Alpha")).unwrap();
        assert!(
            row.contains("Beta") && row.contains("Gamma"),
            "floats share a row: {text}"
        );
        let before = text.lines().position(|l| l.contains("Before")).unwrap();
        let after = text.lines().position(|l| l.contains("After")).unwrap();
        assert!(after - before <= 4, "empty slots must stay compact: {text}");
        assert!(
            text.contains("[4]Block label"),
            "marker joins its block label: {text}"
        );
        assert!(
            text.contains("Lobsters"),
            "a narrow width must not chop words: {text}"
        );
        assert!(
            text.contains("[5]63"),
            "marker and score stay together: {text}"
        );
    }
    #[test]
    fn text_with_no_contrast_against_its_backdrop_loses_its_colour() {
        let html = b"<style>body{background:#fff}.hero{color:#f6f7f9}.dark{background:#111;color:#f6f7f9}</style><p class=hero>Over a photo</p><p class=dark>On dark</p><p style='background:#78766f;color:#404ed3'>Muddy</p><p style='color:#555'>Normal</p>";
        let page = render(html, 40).unwrap();
        let colour_of = |needle: &str| {
            page.runs
                .iter()
                .find(|r| page.lines[r.line][r.start..r.end].contains(needle))
                .map(|r| r.style.color.clone())
        };
        assert_eq!(colour_of("Over a photo"), Some(None));
        assert_eq!(colour_of("On dark"), Some(Some("#f6f7f9".to_string())));
        assert_eq!(colour_of("Normal"), Some(Some("#555".to_string())));
        assert_eq!(colour_of("Muddy"), Some(None));
    }

    #[test]
    fn small_images_without_alt_text_take_one_cell_not_a_bordered_placeholder() {
        let html = b"<p><img src=logo.svg width=18 height=18> Brand</p><p><img src=photo.jpg> Photo</p><p><img src=x.png width=18 alt='Avatar of Sam'> Sam</p>";
        let page = render(html, 40).unwrap();
        let text = page.text();
        assert!(text.contains("\u{25aa} Brand"), "{text}");
        assert!(text.contains("[image] Photo"), "{text}");
        assert!(text.contains("Avatar"), "{text}");
        assert_eq!(page.images.len(), 3);
    }

    #[test]
    fn icon_font_ligature_text_is_not_printed() {
        let html = b"<style>.mi{font-family:'Material Icons'}.fa{font-family:\"Font Awesome 6 Free\",sans-serif}.ok{font-family:Arial,'Material Icons'}</style><a href=/x>Docs <span class=mi>arrow_drop_down</span></a><i class=fa>home</i><p class=ok>Plain text</p>";
        let page = render(html, 40).unwrap();
        let text = page.text();
        assert!(
            !text.contains("arrow_drop_down") && !text.contains("home"),
            "{text}"
        );
        assert!(
            text.contains("Docs") && text.contains("Plain text"),
            "{text}"
        );
    }

    #[test]
    fn explicit_grid_lines_pin_items_and_leave_leading_columns_empty() {
        let html = b"<style>.g{display:grid;grid-template-columns:repeat(12,minmax(0,1fr))}.t{grid-column-start:2;grid-column-end:-2}.s{grid-column:1 / span 6}.e{grid-column:7/13}</style><div class=g><h1 class=t>Wide title that spans the middle ten columns</h1><p class=t>Second centred item</p></div><div class=g><p class=s>Left half</p><p class=e>Right half</p></div>";
        let page = render(html, 120).unwrap();
        let text = page.text();
        let title = text.lines().find(|l| l.contains("Wide title")).unwrap();
        assert!(
            title.starts_with(' ')
                && title.contains("Wide title that spans the middle ten columns"),
            "{text}"
        );
        let halves = text.lines().find(|l| l.contains("Left half")).unwrap();
        assert!(
            halves.contains("Right half") && halves.find("Right").unwrap() > 50,
            "{text}"
        );
    }

    #[test]
    fn aria_hidden_copies_of_the_previous_sibling_are_not_printed_twice() {
        let html = b"<h1>Financial infrastructure to grow your revenue.</h1><h1 aria-hidden=true>Financial infrastructure to grow  your revenue.</h1><p aria-hidden=true>Different but hidden text</p><span aria-hidden=true>x</span>";
        let text = render(html, 80).unwrap().text();
        assert_eq!(
            text.matches("Financial infrastructure").count(),
            1,
            "{text}"
        );
        assert!(text.contains("Different but hidden text"), "{text}");
    }

    #[test]
    fn an_image_link_repeating_a_neighbouring_text_link_does_not_print_the_title_twice() {
        let html = "<div><a href=/story><img src=t.jpg alt='A very long story title here'></a></div><h3><a href=/story>A very long story title here</a></h3><a href=/o><img src=o.jpg alt='Unrelated photo caption text'></a>".as_bytes();
        let text = render(html, 80).unwrap().text();
        assert_eq!(
            text.matches("A very long story title here").count(),
            1,
            "{text}"
        );
        assert!(text.contains("Unrelated photo caption text"), "{text}");
    }

    #[test]
    fn named_grid_areas_place_sidebar_beside_content_and_footer_below() {
        let html = b"<style>.g{display:grid;grid-template:min-content 1fr min-content / 10ch minmax(0,1fr);grid-template-areas:'top top' 'side main' 'foot foot'}.a{grid-area:top}.b{grid-area:side}.c{grid-area:main}.d{grid-area:foot}</style><div class=g><footer class=d>FOOTER</footer><main class=c>MAIN CONTENT</main><nav class=b>SIDEBAR</nav><header class=a>TOPBAR</header></div>";
        let text = render(html, 80).unwrap().text();
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        assert!(lines[0].contains("TOPBAR"), "{text}");
        assert!(
            lines[1].contains("SIDEBAR") && lines[1].contains("MAIN CONTENT"),
            "{text}"
        );
        assert!(lines[1].find("SIDEBAR") < lines[1].find("MAIN"), "{text}");
        assert!(lines[2].contains("FOOTER"), "{text}");
    }

    #[test]
    fn long_alt_text_is_shortened_and_carousel_clones_are_not_repeated() {
        let long = "word ".repeat(40);
        let html = format!("<img src=a.jpg alt='{long}'><div><img src=l.png alt='NVIDIA Logo'> <img src=m.png alt='Barclays Logo'></div><div aria-hidden=true><img src=l.png alt='NVIDIA Logo'> <img src=m.png alt='Barclays Logo'></div><ul><li>Real</li><li class='slick-cloned'>Clone only</li></ul>");
        let text = render(html.as_bytes(), 120).unwrap().text();
        assert!(text.contains('…') && !text.contains(&long), "{text}");
        assert_eq!(text.matches("NVIDIA Logo").count(), 1, "{text}");
        assert!(
            text.contains("Real") && !text.contains("Clone only"),
            "{text}"
        );
    }

    #[test]
    fn empty_aria_hidden_card_links_and_stretched_links_do_not_strand_markers() {
        let html = b"<style>.s{position:absolute;inset:0}</style><div><a aria-hidden=true tabindex=-1 href=/card></a><h2>Card title</h2></div><div><a class=s href=/stretched></a><p>Stretched card</p></div>";
        let page = render(html, 60).unwrap();
        let text = page.text();
        assert!(
            !text.contains("[1]") || text.contains("[1]Stretched") || text.contains("[1]Card"),
            "{text}"
        );
        assert!(
            !page.lines.iter().any(|l| l
                .trim()
                .chars()
                .all(|c| c == '[' || c == ']' || c.is_ascii_digit())
                && !l.trim().is_empty()),
            "{text}"
        );
    }

    #[test]
    fn text_inside_a_zero_width_parent_overflows_instead_of_breaking_into_letters() {
        let html = b"<div style='width:0px'><div><p>Generated more than seventy billion dollars</p></div></div>";
        let text = render(html, 60).unwrap().text();
        assert!(text.contains("Generated"), "{text}");
        assert!(
            text.lines().filter(|l| l.trim().len() == 1).count() == 0,
            "{text}"
        );
    }

    #[test]
    fn off_canvas_drawers_and_far_offscreen_boxes_are_not_printed() {
        let html = b"<style>.d{position:fixed;right:0;transform:translateX(100%)}.d.on{transform:translateX(0)}.s{position:absolute;left:-9999px}.k{position:absolute;transform:translate(0,-100%)}</style><p>Page</p><aside class=d>Drawer menu</aside><aside class='d on'>Open drawer</aside><a class=s href=#x>Skip link</a><div class=k>Parked</div>";
        let text = render(html, 60).unwrap().text();
        assert!(
            text.contains("Page") && text.contains("Open drawer"),
            "{text}"
        );
        assert!(
            !text.contains("Drawer menu")
                && !text.contains("Skip link")
                && !text.contains("Parked"),
            "{text}"
        );
    }

    #[test]
    fn a_link_whose_first_block_is_empty_keeps_its_marker_with_the_label() {
        let html = b"<ul><li><a href=/x><div><img src=a.png alt=''></div><div><b>Stream now</b><p>Comedy</p></div></a></li></ul>";
        let text = render(html, 60).unwrap().text();
        let line = text.lines().find(|l| l.contains("Stream now")).unwrap();
        assert!(line.contains("[1]"), "{text}");
    }

    #[test]
    fn a_grid_link_with_an_empty_first_track_keeps_its_marker_on_the_label_row() {
        let html = b"<ul><li style='display:flex'><a href=/x style='display:grid;background:#000;color:#fff'><div><img src=a.png alt=''></div><div><b>Stream now</b><p>Comedy</p></div></a></li></ul>";
        let page = render(html, 60).unwrap();
        let text = page.text();
        let row = page
            .lines
            .iter()
            .position(|l| l.contains("Stream now"))
            .unwrap();
        assert!(page.lines[row].contains("[1]"), "{text}");
        assert!(!text.contains('•'), "a flex li has no bullet: {text}");
        assert!(page.links.iter().all(|l| l.line == row), "{text}");
    }

    #[test]
    fn an_aria_hidden_thumbnail_link_beside_its_title_link_is_not_printed_twice() {
        let html = b"<div><a href=/v aria-hidden=true tabindex=-1><img src=a.jpg alt=''><span>React Conf</span></a><a href=/v><h3>Keynote</h3></a></div><a href=/o aria-hidden=true tabindex=-1><span>Solo</span></a>";
        let page = render(html, 60).unwrap();
        let text = page.text();
        assert!(text.contains("Keynote") && text.contains("Solo"), "{text}");
        assert!(!text.contains("React Conf"), "{text}");
        assert_eq!(page.links.len(), 2, "{text}");
    }

    #[test]
    fn a_link_that_paints_no_text_is_labelled_from_its_address() {
        let html = b"<a href='/payments/online-checkout.html'><img src=a.png alt=''></a><a href='https://www.example.org/'><svg></svg></a><a href='#top'><svg></svg></a><a href='/x' aria-label='Named'><svg></svg></a>";
        let text = render(html, 80).unwrap().text();
        assert!(text.contains("online checkout"), "{text}");
        assert!(text.contains("example.org"), "{text}");
        assert!(text.contains("Named"), "{text}");
        assert!(!text.contains("top"), "{text}");
    }

    #[test]
    fn long_empty_gaps_shrink_but_links_and_paint_keep_their_rows() {
        let html = "<p>top</p><div style='height:900px'></div><div style='height:900px'></div>\
            <p>middle <a href='/m'>link</a></p><div style='height:900px'></div>\
            <div style='height:900px'></div><div style='height:900px'></div><p>end</p>";
        let page = render(html.as_bytes(), 60).unwrap();
        let text = page.text();
        let longest = text.split('\n').fold((0, 0), |(best, run), line| {
            let run = if line.trim().is_empty() { run + 1 } else { 0 };
            (best.max(run), run)
        });
        assert!(longest.0 <= BLANK_RUN_LIMIT, "gaps stay short: {text:?}");
        let link_line = page.links[0].line;
        assert!(page.lines[link_line].contains("link"), "{text:?}");
        page.validate().unwrap();
    }
    #[test]
    fn top_fixed_bar_late_in_the_dom_is_laid_out_first_once() {
        // YouTube-style: the player shell precedes the app shell that holds the
        // fixed masthead; a browser paints that bar over the top of the page.
        let html = "<style>\
            x-mast{position:fixed;top:0;width:100%}\
            .cookie{position:fixed;bottom:0}\
            .plain{position:fixed}\
            </style>\
            <div id=player><p>PLAYER</p></div>\
            <x-app><x-mast><a href='/'>HEADER</a></x-mast><p>GUIDE</p></x-app>\
            <div class=cookie>COOKIE</div><div class=plain>PLAIN</div>";
        let page = render(html.as_bytes(), 40).unwrap();
        let text = page.text();
        let at = |n: &str| text.find(n).unwrap_or_else(|| panic!("{n} in {text:?}"));
        assert_eq!(text.matches("HEADER").count(), 1, "{text:?}");
        assert!(at("HEADER") < at("PLAYER"), "{text:?}");
        assert!(
            at("PLAYER") < at("GUIDE") && at("GUIDE") < at("COOKIE"),
            "{text:?}"
        );
        assert_eq!(page.links.len(), 1);
        assert_eq!(page.links[0].line, 0);
        // A bar that is not hoisted (hidden) is not rendered anywhere.
        let hidden = render(
            b"<style>x-mast{position:fixed;top:0}</style><p>BODY</p><x-mast hidden>HID</x-mast>",
            40,
        )
        .unwrap();
        assert!(!hidden.text().contains("HID"));
    }
    #[test]
    fn a_closed_details_dropdown_is_not_printed_but_an_accordion_body_is() {
        let html = "<style>.menu{position:absolute;right:0}</style>\
            <details class=lang><summary>EN</summary><div class=menu><a href='/en'>English</a><a href='/vi'>Tieng Viet</a></div></details>\
            <details><summary>Question</summary><p>Answer in the flow</p></details>\
            <details open><summary>Open menu</summary><div class=menu><a href='/x'>Shown</a></div></details>";
        let page = render(html.as_bytes(), 60).unwrap();
        let text = page.text();
        assert!(text.contains("EN") && text.contains("Question"), "{text:?}");
        assert!(
            !text.contains("English") && !text.contains("Tieng Viet"),
            "{text:?}"
        );
        assert!(text.contains("Answer in the flow"), "{text:?}");
        assert!(
            text.contains("Shown"),
            "an open details keeps its menu: {text:?}"
        );
        assert_eq!(page.links.len(), 1, "{:?}", page.links);
    }
    #[test]
    fn layout_accepts_deep_content_and_rejects_excessive_depth() {
        let nested = |depth| {
            format!(
                "{}<button data-metis-node-id='1'>Action</button>{}",
                "<div>".repeat(depth),
                "</div>".repeat(depth)
            )
        };
        let page = render(nested(250).as_bytes(), 80).unwrap();
        assert_eq!(page.links.len(), 1);
        assert!(page.text().contains("Action"));
        let err = render(nested(260).as_bytes(), 80).unwrap_err();
        assert!(err.to_string().contains("DOM complexity limit"));
    }

    #[test]
    fn fixed_headers_use_the_space_reserved_by_body_padding() {
        let html = b"<style>body{padding-top:3ch}</style><link rel=stylesheet href='/nav.css'><body><p>Article</p><header>Top<br>More</header></body>";
        let resources = std::collections::BTreeMap::from([(
            "/nav.css".into(),
            "header{position:fixed;top:0}".into(),
        )]);
        let pinned = render_resources(html, 80, &resources).unwrap();
        assert_eq!(&pinned.lines[..4], ["Top", "More", "", "Article"]);
        let ordinary = render(html, 80).unwrap();
        assert_eq!(&ordinary.lines[..4], ["", "", "", "Article"]);
    }

    #[test]
    fn pinned_bars_follow_active_external_styles_and_inline_position() {
        let html = b"<link rel=stylesheet href='/nav.css' media='(min-width:640px)'><div class=chat>Help</div><p>Article</p><header>Navigation</header>";
        let resources = std::collections::BTreeMap::from([(
            "/nav.css".into(),
            "header{position:FIXED;top:0}.chat{--pin:fixed;position:var(--pin);right:0;bottom:0}"
                .into(),
        )]);
        let wide = render_resources(html, 100, &resources).unwrap();
        assert_eq!(wide.lines[0], "Navigation");
        assert_eq!(wide.lines[wide.dock.unwrap()], "Help");
        let narrow = render_resources(html, 60, &resources).unwrap();
        assert_eq!(narrow.lines[0], "Help");
        assert!(narrow.dock.is_none());
        let inline = render(
            b"<p>Article</p><header style='POSITION:FIXED;top:0'>Navigation</header>",
            80,
        )
        .unwrap();
        assert_eq!(inline.lines[0], "Navigation");
    }

    #[test]
    fn a_bottom_fixed_banner_first_in_the_dom_is_laid_out_after_the_content() {
        let html = "<style>.cookie{position:fixed;bottom:0;left:0;right:0}</style>\
            <div class=cookie><p>We use cookies to run this site.</p><a href='/accept'>Accept</a></div>\
            <header><a href='/'>Home</a></header><main><p>Article body</p></main>";
        let page = render(html.as_bytes(), 60).unwrap();
        let text = page.text();
        let at = |n: &str| text.find(n).unwrap_or_else(|| panic!("{n} in {text:?}"));
        assert!(
            at("Home") < at("Article body") && at("Article body") < at("We use cookies"),
            "{text:?}"
        );
        assert_eq!(text.matches("We use cookies").count(), 1, "{text:?}");
        assert_eq!(page.links.len(), 2);
        assert!(
            page.lines[page.links[1].line].contains("Accept"),
            "{:?}",
            page.links
        );
    }
    #[test]
    fn a_bottom_right_launcher_becomes_the_dock_at_the_end_of_the_page() {
        let html = "<style>.chat{position:fixed;right:20px;bottom:20px}.cookie{position:fixed;bottom:0;left:0;right:0}</style>\
            <div class=chat><a href='/ask'>Ask Phat</a></div>\
            <div class=cookie><p>We use cookies to run this site.</p></div>\
            <p>Body one</p><p>Body two</p>";
        let page = render(html.as_bytes(), 60).unwrap();
        let dock = page.dock.expect("launcher is docked");
        assert_eq!(page.lines.len() - dock, 1, "{:?}", page.lines);
        assert!(page.lines[dock].contains("Ask Phat"), "{:?}", page.lines);
        let cookie = page
            .lines
            .iter()
            .position(|l| l.contains("We use cookies"))
            .unwrap();
        assert!(
            cookie < dock,
            "the banner stays above the pinned launcher: {:?}",
            page.lines
        );
        assert_eq!(page.links[0].line, dock);
        page.validate().unwrap();
        // Only a launcher is pinned; a bottom-left control, a banner or a plain page are not.
        for html in [
            "<style>.b{position:fixed;left:0;bottom:0}</style><p>Body</p><div class=b><a href='/x'>Up</a></div>",
            "<style>.b{position:fixed;right:0;bottom:0}</style><p>Body</p><div class=b><p>We use cookies to improve this site and measure how you use it every day.</p><p>Accept</p><p>Decline</p></div>",
            "<p>Body</p>",
        ] {
            let page = render(html.as_bytes(), 60).unwrap();
            assert!(page.dock.is_none() || page.lines.len() - page.dock.unwrap() <= MAX_DOCK_ROWS, "{:?}", page.dock);
        }
        let plain = render(b"<p>Body</p>", 60).unwrap();
        assert!(plain.dock.is_none());
        // Blank rows removed after layout keep the dock on its row.
        let gaps = render(
            b"<style>.chat{position:fixed;right:0;bottom:0}</style><div class=chat><a href='/ask'>Ask</a></div><p>One</p><div style='height:900px'></div><p>Two</p>",
            60,
        )
        .unwrap();
        let dock = gaps.dock.unwrap();
        assert!(
            gaps.lines[dock].contains("Ask") && dock == gaps.lines.len() - 1,
            "{:?}",
            gaps.lines
        );
    }
    #[test]
    fn a_navigation_row_that_fits_the_line_is_not_squeezed_by_its_neighbours() {
        let html = "<style>.bar{display:flex;align-items:center;justify-content:space-between}\
            .nav{display:flex}.nav a{display:flex;padding:0 2px}p{margin:0}</style>\
            <div class=bar><div><p>Brand</p></div>\
            <div class=nav><a href='/a'><p>Jobs</p></a><a href='/b'><p>Refer and earn rewards</p></a>\
            <a href='/c'><p>Mock interview</p></a></div>\
            <div><button data-metis-node-id=9>Post a new job today</button> <button data-metis-node-id=10>Sign in</button></div></div>";
        let page = render(html.as_bytes(), 80).unwrap();
        let nav = page
            .lines
            .iter()
            .find(|l| l.contains("Jobs"))
            .unwrap_or_else(|| panic!("{:?}", page.lines));
        for label in ["Jobs", "Refer and earn rewards", "Mock interview"] {
            assert!(
                nav.contains(label),
                "{label} stays on the nav row: {:?}",
                page.lines
            );
        }
        // The neighbour gives way (its words wrap) instead of the labels being cut.
        assert!(
            page.lines.iter().any(|l| l.contains("Sign in")),
            "{:?}",
            page.lines
        );
    }
    #[test]
    fn a_launcher_pinned_to_the_bottom_right_floats_at_the_right_edge() {
        let html = "<style>.chat{position:fixed;right:20px;bottom:20px}.top{position:fixed;left:0;bottom:0}</style>\
            <p>Body text</p><div class=chat><a href='/ask'>Ask Phat</a></div><div class=top><a href='/up'>Up</a></div>";
        let page = render(html.as_bytes(), 40).unwrap();
        let row = page.lines.iter().find(|l| l.contains("Ask Phat")).unwrap();
        assert!(
            row.starts_with(' ') && row.trim_end().len() >= 36,
            "right aligned: {row:?}"
        );
        let left = page.lines.iter().find(|l| l.contains("Up")).unwrap();
        assert!(
            left.trim_start().len() == left.len() || left.starts_with('['),
            "left stays left: {left:?}"
        );
        assert_eq!(page.links.len(), 2);
        // A banner with real text stays an ordinary block, and a panel marked hidden is not counted.
        let banner = render(
            b"<style>.b{position:fixed;right:0;bottom:0}</style><p>Body</p><div class=b><p>We use cookies to improve this site and measure traffic.</p><p>Accept</p></div>",
            60,
        )
        .unwrap();
        assert!(
            banner.lines.iter().any(|l| l.starts_with("We use cookies")),
            "{:?}",
            banner.lines
        );
        let with_panel = render(
            b"<style>.c{position:fixed;right:20px;bottom:20px}</style><p>Body</p><div class=c><button data-metis-node-id=3>Ask</button><section hidden><p>A long hidden panel with plenty of text that must not count as visible.</p></section></div>",
            40,
        )
        .unwrap();
        let ask = with_panel.lines.iter().find(|l| l.contains("Ask")).unwrap();
        assert!(ask.starts_with(' '), "{ask:?}");
    }
    #[test]
    fn positioned_actions_keep_links_without_reserving_flex_tracks() {
        let page = render(
            br#"<style>
              .floating { position:relative; position:fixed; position:invalid }
              .overlay { position:absolute }
            </style>
            <main style="display:flex">
              <a class="floating" href="/assistant">Open assistant</a>
              <div>Primary content keeps the full width</div>
              <button class="overlay" data-metis-node-id="7">Close</button>
            </main>"#,
            40,
        )
        .unwrap();
        // A leading overlay keeps its document position (a fixed header bar);
        // later overlays follow the content.
        let text = page.text();
        let at = |needle: &str| text.find(needle).unwrap();
        assert!(at("Open assistant") < at("Primary content keeps the full width"));
        assert!(at("Primary content keeps the full width") < at("Close"));
        assert!(text.contains("Primary content keeps the full width"));
        assert_eq!(page.links.len(), 2);
        assert!(page.lines[page.links[0].line].contains("Open assistant"));
        assert!(page.lines[page.links[1].line].contains("Close"));
    }

    #[test]
    fn table_tracks_respect_row_group_visibility_and_inheritance() {
        let page = render(
            br#"<table>
              <thead hidden><tr style="display:table-row"><td><a href="/group">Hidden group</a></td></tr></thead>
              <tbody style="color:green">
                <tr style="display:none"><td><a href="/row">Hidden row</a></td></tr>
                <tr hidden style="display:table-row">
                  <td><a href="/first">First</a></td>
                  <td hidden><a href="/cell">Hidden cell</a></td>
                  <td><a href="/second">Second</a></td>
                </tr>
                <tr style="visibility:hidden"><td><a href="/invisible">Invisible</a></td></tr>
              </tbody>
            </table>"#,
            80,
        ).unwrap();
        assert_eq!(
            page.links
                .iter()
                .map(|link| link.target.as_str())
                .collect::<Vec<_>>(),
            ["/first", "/second"]
        );
        let line = &page.lines[page.links[0].line];
        assert_eq!(page.links[0].line, page.links[1].line);
        assert_eq!(line.matches(" | ").count(), 1, "{line}");
        assert!(line.ends_with("[2]Second"), "{line}");
        assert!(page
            .runs
            .iter()
            .any(|run| run.style.color.as_deref() == Some("green")));
        assert!(!page.text().contains("Hidden"));
    }

    #[test]
    fn author_display_can_reveal_an_html_hidden_element_in_flex() {
        let html = br#"
          <style>.shown { display: block } .off { display: none !important }</style>
          <main style="display:flex">
            <div hidden class="shown"><a href="/visible">Visible</a></div>
            <div hidden class="off" style="display:block"><a href="/off">Off</a></div>
            <div hidden="until-found" class="shown"><a href="/find">Find later</a></div>
            <div hidden style="display:invalid"><a href="/invalid">Invalid</a></div>
            <template style="display:block"><a href="/inert">Inert</a></template>
            <div hidden style="display:block"><a href="/inline">Inline reveal</a></div>
          </main>
        "#;
        let page = render(html, 80).unwrap();
        assert_eq!(
            page.links
                .iter()
                .map(|link| link.target.as_str())
                .collect::<Vec<_>>(),
            ["/visible", "/inline"]
        );
        let blocked = render_with_policy(
            html,
            80,
            &Default::default(),
            "https://fixture.invalid/",
            &["style-src 'none'".into()],
        )
        .unwrap();
        assert!(blocked.links.is_empty(), "{:?}", blocked.links);
    }

    fn flex_columns(html: &str, width: usize) -> Vec<String> {
        render(html.as_bytes(), width)
            .unwrap()
            .lines
            .into_iter()
            .filter(|line| !line.trim().is_empty())
            .collect()
    }
    #[test]
    fn flex_items_size_by_content_grow_and_basis_not_equal_tracks() {
        // `flex: 1` takes the rest; the fixed 20px (3 cell) sidebar does not.
        let lines = flex_columns(
            "<div style='display:flex'><div style='flex:1'>Main</div><div style='flex:0 0 200px'>Side</div></div>",
            60,
        );
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].find("Side"), Some(40), "{lines:?}");
        // Without grow, items stay content-sized and left-aligned.
        let lines = flex_columns(
            "<div style='display:flex'><span>One</span><span>Two</span></div>",
            60,
        );
        assert_eq!(lines[0].trim_end(), "OneTwo");
    }
    #[test]
    fn a_flex_shorthand_resets_an_earlier_flex_basis() {
        // YouTube search: the basis left over from the first rule squeezed the page to one column.
        let lines = flex_columns(
            "<style>.c{flex:1;flex-basis:0.000001px;min-width:0}.c.c{width:100%;flex:none}</style>
             <div style='display:flex;justify-content:center'><div class='c'>One two three</div></div>",
            60,
        );
        assert_eq!(lines, ["One two three"]);
        // The other order still lets the longhand win.
        let lines = flex_columns(
            "<div style='display:flex'><div style='flex:none;flex-basis:20ch'>A</div><div>B</div></div>",
            60,
        );
        assert_eq!(lines[0].find('B'), Some(20), "{lines:?}");
    }
    #[test]
    fn inline_flex_neighbours_share_a_row_and_wrap() {
        let html = "<style>.chip{display:inline-flex;margin-right:1ch}.chip div{display:block}</style>
            <div><i class='chip'><div>Alpha</div></i><i class='chip'><div>Beta</div></i><i class='chip'><div>Gamma</div></i></div>";
        assert_eq!(flex_columns(html, 60)[0].trim_end(), "Alpha Beta Gamma");
        let narrow = flex_columns(html, 12);
        assert_eq!(narrow.len(), 2, "{narrow:?}");
    }
    #[test]
    fn a_label_row_inside_a_card_link_keeps_its_layout() {
        let row = "<div style='display:flex;gap:2ch'><div>Hanoi</div><div>Full time</div></div>";
        let lines = flex_columns(&format!("<a href='/job'><h6>Engineer</h6>{row}</a>"), 60);
        assert!(
            lines.iter().any(|line| line.contains("Hanoi  Full time")),
            "{lines:?}"
        );
        // Right after the number, a short flex label still stays beside it.
        let lines = flex_columns(
            "<a href='/x'><span style='display:flex'>Label</span></a>",
            60,
        );
        assert_eq!(lines[0].trim_end(), "[1]Label");
    }
    #[test]
    fn flex_percentage_items_do_not_compound_in_nested_containers() {
        // MUI-style Grid: container > item(50%) > container > item(50%).
        let html = "<div style='display:flex;flex-wrap:wrap;width:100%'>
            <div style='flex-basis:50%;max-width:50%'>
              <div style='display:flex;flex-wrap:wrap;width:100%'>
                <div style='flex-basis:50%;max-width:50%'>AAAA BBBB CCCC DDDD</div>
                <div style='flex-basis:50%;max-width:50%'>EEEE FFFF GGGG HHHH</div>
              </div>
            </div>
            <div style='flex-basis:50%;max-width:50%'>IIII</div>
          </div>";
        for width in [80usize, 160, 240] {
            let lines = flex_columns(html, width);
            // The first inner item gets a quarter of the page, not an eighth.
            let first = lines[0].find("AAAA").unwrap();
            let second = lines[0].find("EEEE").unwrap();
            assert_eq!(second - first, width / 4, "width {width}: {lines:?}");
            assert_eq!(lines[0].find("IIII"), Some(width / 2), "width {width}");
        }
    }
    #[test]
    fn flex_justify_content_distributes_leftover_space() {
        let html = |justify: &str| {
            format!("<div style='display:flex;justify-content:{justify}'><span>L</span><span>R</span></div>")
        };
        let between = flex_columns(&html("space-between"), 40);
        assert_eq!(between[0].find('R'), Some(39), "{between:?}");
        let end = flex_columns(&html("flex-end"), 40);
        assert_eq!(end[0].find('L'), Some(38), "{end:?}");
        let center = flex_columns(&html("center"), 40);
        assert_eq!(center[0].find('L'), Some(19), "{center:?}");
    }
    #[test]
    fn flex_row_reverse_flips_order_and_packing() {
        let lines = flex_columns(
            "<div style='display:flex;flex-direction:row-reverse'><span>A</span><span>B</span></div>",
            20,
        );
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].trim(), "BA");
        assert!(
            lines[0].starts_with(' ') && lines[0].len() >= 19,
            "{:?}",
            lines[0]
        );
        let order = flex_columns(
            "<div style='display:flex'><span style='order:2'>C</span><span>A</span><span style='order:1'>B</span></div>",
            20,
        );
        assert_eq!(order[0].trim(), "ABC");
    }
    #[test]
    fn flex_align_items_places_short_items_in_the_row() {
        let tall = "<div>x<br>y<br>z</div>";
        let row = |align: &str, own: &str| {
            let html = format!(
                "<div style='display:flex;{align}'>{tall}<span style='{own}'>M</span></div>"
            );
            render(html.as_bytes(), 20)
                .unwrap()
                .lines
                .iter()
                .position(|line| line.contains('M'))
                .unwrap()
        };
        assert_eq!(row("", ""), 0);
        assert_eq!(row("align-items:center", ""), 1);
        assert_eq!(row("align-items:flex-end", ""), 2);
        assert_eq!(row("align-items:center", "align-self:flex-start"), 0);
        assert_eq!(row("align-items:bogus", ""), 0);
    }
    #[test]
    fn flex_auto_margins_absorb_free_space() {
        let lines = flex_columns(
            "<div style='display:flex'><span>Logo</span><span style='margin-left:auto'>Menu</span></div>",
            30,
        );
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("Logo"), "{:?}", lines[0]);
        assert!(lines[0].trim_end().ends_with("Menu"), "{:?}", lines[0]);
        assert_eq!(lines[0].trim_end().chars().count(), 30);
        let centered = flex_columns(
            "<div style='display:flex'><span style='margin:0 auto'>Mid</span></div>",
            21,
        );
        assert_eq!(centered[0].find("Mid"), Some(9), "{:?}", centered[0]);
    }
    #[test]
    fn grid_auto_fit_columns_follow_the_available_width() {
        let items: String = (1..=8).map(|n| format!("<div>i{n}</div>")).collect();
        let grid = |width| {
            flex_columns(
                &format!(
                    "<div style='display:grid;grid-template-columns:repeat(auto-fit,minmax(10ch,1fr))'>{items}</div>"
                ),
                width,
            )
        };
        let wide = grid(40);
        assert_eq!(wide.len(), 2, "{wide:?}");
        assert!(wide[0].contains("i1") && wide[0].contains("i4") && !wide[0].contains("i5"));
        let narrow = grid(22);
        assert_eq!(narrow.len(), 4, "{narrow:?}");
        assert!(narrow[0].contains("i1") && narrow[0].contains("i2") && !narrow[0].contains("i3"));
        let tiny = grid(9);
        assert_eq!(tiny.len(), 8, "{tiny:?}");
    }
    #[test]
    fn grid_items_can_span_columns_and_auto_place_around_them() {
        let lines = flex_columns(
            "<div style='display:grid;grid-template-columns:1fr 1fr;gap:0'><div style='grid-column:1 / -1'>Header</div><div>L</div><div>R</div><div style='grid-column:span 2'>Footer</div></div>",
            20,
        );
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(lines[0].trim(), "Header");
        assert!(lines[1].starts_with('L') && lines[1].trim_end().ends_with('R'));
        assert_eq!(lines[2].trim(), "Footer");
    }
    #[test]
    fn unsupported_grid_templates_keep_a_single_column() {
        for template in [
            "[full-start] 1fr [full-end]",
            "subgrid",
            "repeat(auto-fit, 1fr 2fr)",
        ] {
            let lines = flex_columns(
                &format!("<div style='display:grid;grid-template-columns:{template}'><div>One</div><div>Two</div></div>"),
                30,
            );
            assert_eq!(lines.len(), 2, "{template}: {lines:?}");
        }
    }
    #[test]
    fn flex_rows_wrap_when_minimum_sizes_do_not_fit() {
        let html = "<div style='display:flex'><div style='width:200px'>aaa</div><div style='width:200px'>bbb</div><div style='width:200px'>ccc</div></div>";
        // 25 cells each cannot share 40 columns without wrapping.
        let lines = flex_columns(html, 40);
        assert!(lines.len() >= 2, "{lines:?}");
        assert!(lines.iter().all(|line| line.chars().count() <= 40));
        let all = lines.join(" ");
        assert!(all.contains("aaa") && all.contains("bbb") && all.contains("ccc"));
    }
    #[test]
    fn calc_and_fractional_percent_widths_resolve() {
        let lines = flex_columns(
            "<div style='display:flex;width:calc(100% - 16px)'><div style='flex-basis:33.333333%'>x</div><div>y</div></div>",
            48,
        );
        // calc(100% - 16px) is 48 - 2 = 46 cells; a third of that is 15.
        assert_eq!(lines[0].find('y'), Some(15), "{lines:?}");
    }
    #[test]
    fn flex_layout_keeps_words_whole_at_every_terminal_width() {
        let html = "<div style='display:flex;flex-wrap:wrap;width:100%;max-width:1280px'>
            <div style='flex-basis:50%;max-width:50%'>
              <div style='display:flex;border:1px solid #000;padding:16px 28px'>
                <button style='display:inline-flex'>Khám phá việc làm</button>
              </div>
              <p>Tìm các vị trí công nghệ đã được xác minh</p>
            </div>
            <div style='flex-basis:50%;max-width:50%'><p>Mức thưởng giới thiệu minh bạch</p></div>
          </div>";
        let words = [
            "Khám",
            "phá",
            "việc",
            "làm",
            "Tìm",
            "các",
            "vị",
            "trí",
            "công",
            "nghệ",
            "Mức",
            "thưởng",
            "minh",
            "bạch",
        ];
        for width in [40usize, 60, 80, 110, 150, 190, 240] {
            let page = render(html.as_bytes(), width).unwrap();
            let tokens: std::collections::HashSet<&str> = page
                .lines
                .iter()
                .flat_map(|line| line.split_whitespace())
                .collect();
            for word in words {
                assert!(
                    tokens.contains(word),
                    "width {width}: {word} split\n{}",
                    page.text()
                );
            }
            assert!(
                page.lines.iter().all(|line| line.chars().count() <= width),
                "width {width} overflowed"
            );
        }
    }
    #[test]
    fn grid_and_flex_do_not_place_non_rendered_children_in_tracks() {
        for display in ["grid;grid-template-columns:1fr 1fr", "flex"] {
            let html = format!(
                "<main style='display:{display}'><div>Left</div>
                 <div hidden>Hidden</div><template>Template</template>
                 <script type='application/json'>{{}}</script><div style='display:none'>CSS hidden</div>
                 <div style='visibility:hidden'>Invisible</div><div>Next row</div></main>"
            );
            let page = render(html.as_bytes(), 48).unwrap();
            let lines: Vec<_> = page
                .lines
                .iter()
                .filter(|line| !line.trim().is_empty())
                .collect();
            if display == "flex" {
                assert_eq!(lines.len(), 1, "{}", page.text());
                // Content-sized items: Left (4) + Invisible (9) precede Next row. Hidden,
                // template, script and CSS-hidden children contribute no cells.
                assert_eq!(lines[0].find("Next row"), Some(13), "{}", page.text());
            } else {
                assert_eq!(lines.len(), 2, "{}", page.text());
                assert_eq!(lines[0].trim(), "Left");
                assert_eq!(lines[1].trim_end(), "Next row");
            }
            assert!(!page.text().contains("Hidden"));
        }
    }
    #[test]
    fn flex_column_and_background_cascade_are_stable() {
        let html=b"<div style='display:flex;flex-direction:column;background:#123;background-color:white'><p>First</p><p>Second</p></div>";
        for _ in 0..20 {
            let page = render(html, 60).unwrap();
            assert_eq!(page.lines, vec!["First", "Second"]);
            assert!(page
                .runs
                .iter()
                .all(|r| r.style.background.as_deref() == Some("white")));
        }
    }
    #[test]
    fn presentational_table_keeps_centered_search_controls() {
        let page=render(b"<table cellpadding='0' cellspacing='0'><tr><td width='25%'></td><td align='center'><input value='Search'></td><td width='25%'><a href='/advanced'>Advanced</a></td></tr></table>",80).unwrap();
        let line = page
            .lines
            .iter()
            .find(|line| line.contains("[Search]"))
            .unwrap();
        assert!(!line.contains('|'));
        assert!((30..45).contains(&line.find("[Search]").unwrap()), "{line}");
        assert!(page.lines[page.links[0].line].contains("Advanced"));
        page.validate().unwrap();
    }
    #[test]
    fn content_links_and_hidden_nodes() {
        let p=render(b"<title>Title</title><h1>Hello</h1><p>A <a href='/next'>next</a> page</p><script>secret</script><div hidden>hidden</div><div style='display: none'>gone</div>",80).unwrap();
        assert_eq!(p.title, "Title");
        assert_eq!(p.text(), "Hello\nA [1]next page");
        assert_eq!(p.links[0].target, "/next");
        assert_eq!(p.links[0].line, 1);
    }
    #[test]
    fn display_rejects_invalid_overrides_and_respects_multi_keyword_flow() {
        let page = render(
            b"<style>.hidden {display:none} .hidden {display:bogus} .restored {display:block   flow-root}</style><div class=hidden>Secret <a href='/secret'>Hidden link</a></div><span>Lead</span><span class='hidden restored'>Restored</span><div>Start<div style='display:inline flow'> middle</div> end</div>",
            80,
        )
        .unwrap();
        assert_eq!(page.lines, ["Lead", "Restored", "Start middle end"]);
        assert!(page.links.is_empty());
    }

    #[test]
    fn white_space_pre_wrap_keeps_spaces_and_breaks_but_wraps_long_lines() {
        let style = "<style>div{white-space:pre-wrap}</style>";
        let page = |body: &str| render(format!("{style}{body}").as_bytes(), 20).unwrap();
        let wrapped = page("<div>alpha  beta gamma delta epsilon\n  next <b>bold</b>word</div>");
        assert_eq!(
            wrapped.lines,
            ["alpha  beta gamma ", "delta epsilon", "  next boldword"]
        );
        // Spaces at the end of a full row do not indent the next one.
        assert_eq!(
            page("<div>abcdefghijklmnopqrst   next</div>").lines,
            ["abcdefghijklmnopqrst", "next"]
        );
        let long = page(&format!("<div>{}</div>", "x".repeat(50)));
        assert_eq!(long.lines.len(), 3, "{:?}", long.lines);
        // `pre` itself never wraps.
        let pre = render(b"<pre>one two three four five six</pre>", 20).unwrap();
        assert_eq!(pre.lines, ["one two three four five six"]);
        // A bubble inside a panel wraps within its own box.
        let bubble = render(b"<style>.log{display:flex;flex-direction:column}p{white-space:pre-wrap;max-width:80%;border:1px solid #999;padding:0 8px;align-self:flex-start}</style><div class=log><p>one two three four five six seven eight nine ten eleven twelve</p></div>", 40).unwrap();
        assert!(
            bubble
                .lines
                .iter()
                .all(|line| UnicodeWidthStr::width(line.trim_end()) <= 32),
            "{:?}",
            bubble.lines
        );
        assert!(bubble.text().contains("twelve"), "{:?}", bubble.lines);
    }

    #[test]
    fn white_space_pre_line_preserves_breaks_without_collapsing_nonbreaking_spaces() {
        let page = render(
            b"<style>div{white-space:pre-line} div{white-space:invalid}</style><div>one&nbsp;&nbsp;two   three<span style='white-space:inherit'>\r\n\n four\t five</span><b style='white-space:initial'>\n six</b></div>",
            80,
        )
        .unwrap();
        assert_eq!(
            page.lines,
            ["one\u{a0}\u{a0}two three", "", "four five six"]
        );
    }

    #[test]
    fn stylesheet_controls_visibility_and_preformatted_flow() {
        let p = render(b"<style>.hide {display:none} #code {white-space: pre}</style><div class='hide'>secret</div><div id='code'>a  b</div><div>visible</div>",80).unwrap();
        assert_eq!(p.lines, vec!["a  b", "visible"]);
    }
    #[test]
    fn box_spacing_width_and_css_override_of_pre_defaults() {
        let page=render(b"<div style='width:12ch;padding:1ch 2ch;margin:1ch'>alpha beta gamma</div><p>after</p><pre style='white-space:normal'>a  b</pre>",40).unwrap();
        assert_eq!(
            page.lines,
            vec!["", "", "   alpha beta", "   gamma", "", "after", "a b"]
        );
    }
    #[test]
    fn tables_align_columns_and_remap_links_and_styles() {
        let page=render("<table><tr><th>项目</th><th>Value</th></tr><tr><td><a href='/next'>A</a></td><td style='color:red'>12</td></tr><tr><td>Long</td><td>3</td></tr></table>".as_bytes(),40).unwrap();
        assert_eq!(page.lines, vec!["项目 | Value", "[1]A | 12", "Long | 3"]);
        assert_eq!(page.links[0].line, 1);
        assert!(page
            .runs
            .iter()
            .any(|r| r.line == 1 && r.style.color.as_deref() == Some("red")));
        page.validate().unwrap();
    }
    #[test]
    fn csp_controls_styles_forms_and_document_base() {
        let page=render_with_policy(b"<base href='https://evil.test/'><style>p {display:none}</style><p style='color:red'>visible</p><form action='/submit'></form>",80,&Default::default(),"https://example.com/",&["style-src 'none'; form-action 'none'; base-uri 'self'".into()]).unwrap();
        assert_eq!(page.base_url, "https://example.com/");
        assert!(page.text().contains("visible"));
        assert!(!page.forms[0].supported);
        assert!(!page
            .runs
            .iter()
            .any(|r| r.style.color.as_deref() == Some("red")));
    }
    #[test]
    fn grapheme_clusters_are_not_split_or_overcounted() {
        let page = render("<p>12345678👨‍👩‍👧‍👦ab é</p>".as_bytes(), 10).unwrap();
        assert_eq!(page.lines[0], "12345678👨‍👩‍👧‍👦");
        assert_eq!(page.lines[1], "ab é");
    }
    #[test]
    fn code_keeps_indentation_and_wide_lines() {
        let p = render(
            b"<pre>fn main() {\n\tprintln!(\"long code line\");\n}</pre>",
            10,
        )
        .unwrap();
        assert_eq!(
            p.lines,
            vec!["fn main() {", "    println!(\"long code line\");", "}"]
        );
    }
    #[test]
    fn wraps_unicode_and_whitespace_across_elements() {
        let p = render("<p>hello <b>wide</b> world 世界世界</p>".as_bytes(), 10).unwrap();
        assert_eq!(p.lines, vec!["hello wide", "world", "世界世界"]);
    }
    #[test]
    fn rejects_control_sequences_in_ipc() {
        let mut p = render(b"<p>ok</p>", 80).unwrap();
        p.lines[0].push('\x1b');
        assert!(p.validate().is_err());
    }
    #[test]
    fn malformed_html_and_limits() {
        assert!(render(b"<p>broken<b>but readable", 80)
            .unwrap()
            .text()
            .contains("brokenbut readable"));
        assert!(render(&vec![b'x'; MAX_INPUT + 1], 80).is_err());
    }
}
