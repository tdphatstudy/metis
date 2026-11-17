//! Terminal layout owned by Metis. HTML parsing is delegated to html5ever via scraper.
use anyhow::{bail, Result};
use ego_tree::NodeRef;
use scraper::{node::Node, ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub const MAX_INPUT: usize = 2_000_000;
pub const MAX_OUTPUT: usize = 8_000_000;
pub const MAX_NODES: usize = 50_000;
pub const MAX_LINES: usize = 30_000;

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

struct Layout {
    page: Page,
    line: String,
    cells: usize,
    width: usize,
    left: usize,
    space: bool,
    visited: usize,
    painting: bool,
    sheet: std::rc::Rc<crate::css::Sheet>,
    style: TextStyle,
    policy: crate::csp::Policy,
}
impl Layout {
    fn push(&mut self, c: char) -> Result<()> {
        let start = self.line.len();
        self.line.push(c);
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
    fn boundary(&mut self) -> Result<()> {
        if !self.line.is_empty() {
            self.flush()?;
        }
        self.space = false;
        Ok(())
    }
    fn normal(&mut self, text: &str) -> Result<()> {
        // Tokenize without losing whitespace boundaries between DOM text nodes.
        let mut word = String::new();
        for c in text.chars() {
            if c.is_whitespace() {
                if !word.is_empty() {
                    self.word(&word)?;
                    word.clear();
                }
                self.space = true;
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
        let rows: Vec<Vec<_>> = element
            .select(&selector)
            .filter(|row| crate::html_tree::active(*row))
            .filter(|row| {
                row.ancestors()
                    .filter_map(ElementRef::wrap)
                    .find(|e| e.value().name() == "table")
                    .is_some_and(|t| t.id() == node.id())
            })
            .take(1025)
            .map(|row| {
                row.children()
                    .filter_map(ElementRef::wrap)
                    .filter(|e| matches!(e.value().name(), "td" | "th"))
                    .collect()
            })
            .collect();
        if rows.is_empty() || rows.len() > 1024 {
            return Ok(false);
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0
            || columns > 16
            || rows.iter().flatten().any(|e| {
                ["colspan", "rowspan"]
                    .iter()
                    .any(|name| e.value().attr(name).is_some_and(|v| v != "1"))
            })
        {
            return Ok(false);
        }
        let left = self.left;
        let limit = self.width;
        let presentation = element.value().attr("role") == Some("presentation")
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
        for row in &rows {
            for (col, cell) in row.iter().enumerate() {
                let text = crate::html_tree::text(*cell);
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let width = unicode_width::UnicodeWidthStr::width(text.as_str());
                widths[col] = widths[col].max(width.clamp(3, 40));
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
                }
            }
        }
        let requested: Vec<_> = (0..columns)
            .map(|col| {
                rows.iter().filter_map(|row| row.get(col)).find_map(|cell| {
                    self.sheet
                        .style_allowed(
                            *cell,
                            parent,
                            self.policy.inline(
                                cell.value().attr("style").unwrap_or(""),
                                false,
                                true,
                                None,
                            ),
                        )
                        .width
                })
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
        while widths.iter().sum::<usize>() > available {
            let Some((index, _)) = widths
                .iter()
                .enumerate()
                .filter(|(_, w)| **w > 3)
                .max_by_key(|(_, w)| **w)
            else {
                break;
            };
            widths[index] -= 1;
        }
        self.columns(rows, parent, depth, widths, separator, 0)?;
        Ok(true)
    }
    fn columns(
        &mut self,
        rows: Vec<Vec<ElementRef<'_>>>,
        parent: &crate::css::Style,
        depth: usize,
        mut widths: Vec<usize>,
        separator: &str,
        row_gap: usize,
    ) -> Result<()> {
        struct Cell {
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
        for row in rows {
            let mut cells = Vec::new();
            for (column, cell) in row.into_iter().enumerate() {
                let first_run = self.page.runs.len();
                let first_link = self.page.links.len();
                let first_image = self.page.images.len();
                let first_video = self.page.videos.len();
                let first_background = self.page.backgrounds.len();
                let first_border = self.page.borders.len();
                self.left = 0;
                self.width = widths[column];
                self.walk(*cell, depth, parent)?;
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
                let align = match cell.value().attr("align") {
                    Some("center") => 1,
                    Some("right") => 2,
                    _ => 0,
                };
                cells.push(Cell {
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
        for row in rendered {
            let base =
                self.page.lines.len() + usize::from(self.page.lines.len() > table_base) * row_gap;
            let height = row.iter().map(|c| c.lines.len()).max().unwrap_or(1);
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
    fn grid(
        &mut self,
        node: NodeRef<'_, Node>,
        style: &crate::css::Style,
        depth: usize,
    ) -> Result<bool> {
        use crate::css::Track;
        if !style.flex && !style.grid {
            return Ok(false);
        }
        if node
            .children()
            .any(|child| matches!(child.value(),Node::Text(text) if !text.trim().is_empty()))
        {
            return Ok(false);
        }
        let children: Vec<_> = node
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|child| {
                !self
                    .sheet
                    .style_allowed(
                        *child,
                        style,
                        self.policy.inline(
                            child.value().attr("style").unwrap_or(""),
                            false,
                            true,
                            None,
                        ),
                    )
                    .hidden
            })
            .take(1025)
            .collect();
        if children.is_empty() || children.len() > 1024 {
            return Ok(false);
        }
        let mut tracks = style
            .columns
            .clone()
            .unwrap_or_else(|| vec![Track::Fraction(1); children.len().min(16)]);
        let available = self.width.saturating_sub(self.left).max(1);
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
        let rows = children.chunks(count).map(|row| row.to_vec()).collect();
        self.columns(rows, style, depth, widths, &" ".repeat(gap), style.row_gap)?;
        Ok(true)
    }
    fn walk(
        &mut self,
        node: NodeRef<'_, Node>,
        depth: usize,
        inherited: &crate::css::Style,
    ) -> Result<()> {
        self.visited += 1;
        if depth > 256 || self.visited > MAX_NODES {
            bail!("DOM complexity limit exceeded");
        }
        let mut block = false;
        let old_left = self.left;
        let old_width = self.width;
        let mut content_start = 0;
        let mut background = None;
        let mut border = None;
        let mut padding = [0usize; 4];
        let mut border_cells = [0usize; 4];
        let mut style = inherited.clone();
        match node.value() {
            Node::Text(t) => {
                self.set_paint(inherited);
                if inherited.preserve {
                    self.pre(t)?;
                } else {
                    self.normal(t)?;
                }
                return Ok(());
            }
            Node::Element(el) => {
                let tag = el.name();
                if matches!(
                    tag,
                    "head" | "script" | "style" | "template" | "iframe" | "noscript"
                ) || el.attr("hidden").is_some()
                {
                    return Ok(());
                }
                style = self.sheet.style_allowed(
                    ElementRef::wrap(node).expect("element node"),
                    inherited,
                    self.policy
                        .inline(el.attr("style").unwrap_or(""), false, true, None),
                );
                self.set_paint(&style);
                if matches!(tag, "html" | "body") {
                    self.page.canvas = self.style.clone();
                }
                if style.hidden {
                    return Ok(());
                }
                block = matches!(
                    tag,
                    "address"
                        | "article"
                        | "aside"
                        | "blockquote"
                        | "body"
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
                );
                block |=
                    matches!(tag, "td" | "th") && style.borders.iter().any(|side| side.cells() > 0);
                block = style.block.unwrap_or(block);
                if block {
                    self.boundary()?;
                    self.blank(style.margin[0])?;
                    let available = old_width.saturating_sub(old_left).max(1);
                    border_cells = std::array::from_fn(|side| style.borders[side].cells());
                    border_cells[3] = border_cells[3].min(available.saturating_sub(1));
                    border_cells[1] =
                        border_cells[1].min(available.saturating_sub(border_cells[3] + 1));
                    let mut remaining = available - border_cells[3] - border_cells[1];
                    let margin_left = style.margin[3].min(remaining.saturating_sub(1));
                    remaining -= margin_left;
                    padding = style.padding;
                    padding[3] = padding[3].min(remaining.saturating_sub(1));
                    remaining -= padding[3];
                    let margin_right = style.margin[1].min(remaining.saturating_sub(1));
                    remaining -= margin_right;
                    padding[1] = padding[1].min(remaining.saturating_sub(1));
                    let content = remaining - padding[1];
                    self.left = old_left + margin_left + border_cells[3] + padding[3];
                    let mut width = style.width.map(|w| w.resolve(content)).unwrap_or(content);
                    if let Some(max) = style.max_width {
                        width = width.min(max.resolve(content));
                    }
                    if let Some(min) = style.min_width {
                        width = width.max(min.resolve(content));
                    }
                    self.width = self.left + width.clamp(1, content);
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

                if tag == "form" && !style.invisible && self.page.forms.len() < 64 {
                    let mut form = crate::forms::parse(ElementRef::wrap(node).expect("element"));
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
                if tag == "li" {
                    self.normal("• ")?;
                }
                if matches!(tag, "td" | "th") && !self.line.is_empty() {
                    self.normal(" | ")?;
                }
                if tag == "video" {
                    let element = ElementRef::wrap(node).expect("video element");
                    let sources = if let Some(source) = el.attr("src") {
                        vec![source]
                    } else {
                        element
                            .children()
                            .filter_map(ElementRef::wrap)
                            .filter(|child| child.value().name() == "source")
                            .filter_map(|child| child.value().attr("src"))
                            .take(4)
                            .collect()
                    };
                    for source in sources {
                        if style.invisible || self.page.videos.len() >= 32 {
                            break;
                        }
                        if source.len() <= 8192 {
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
                    self.normal(el.attr("alt").unwrap_or("[image]"))?;
                }
                if tag == "input" && el.attr("type") != Some("hidden") {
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
                }
                if tag == "button" && !style.invisible && el.attr("disabled").is_none() {
                    if let Some(id) = el.attr("data-metis-node-id").and_then(|s| s.parse().ok()) {
                        self.page.links.push(Link {
                            target: "Button".into(),
                            line: self.page.lines.len(),
                            form: None,
                            node_id: Some(id),
                            click_only: true,
                            download: None,
                        });
                        self.normal(&format!("[{}]", self.page.links.len()))?;
                    }
                }
                if tag == "a" && !style.invisible {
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
                    }
                }
            }
            _ => {}
        }
        let table = ElementRef::wrap(node).is_some_and(|e| e.value().name() == "table");
        if !(table && self.table(node, &style, depth + 1)?
            || !table && self.grid(node, &style, depth + 1)?)
        {
            for child in node.children() {
                self.walk(child, depth + 1, &style)?;
            }
        }
        if block {
            self.boundary()?;
            if let Some(height) = style.height {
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
            self.blank(style.margin[2])?;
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
    if html.len() > MAX_INPUT {
        bail!("HTML exceeds input limit");
    }
    let document = Html::parse_document(&String::from_utf8_lossy(html));
    if document.tree.nodes().count() > MAX_NODES {
        bail!("DOM node limit exceeded");
    }
    let policies = crate::csp::combined(&document, headers)?;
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
    let mut sheet = crate::css::Sheet::new(width);
    let mut requested = Vec::new();
    for node in document
        .select(&Selector::parse("style,link,script[src]").expect("static selector"))
        .filter(|node| crate::html_tree::active(*node))
    {
        match node.value().name() {
            "style" if sheet.matches_media(node.value().attr("media")) => {
                let text = node.text().collect::<String>();
                if policy.inline(&text, false, false, node.value().attr("nonce")) {
                    sheet.add(&text);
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
                            sheet.matches_media(node.value().attr("media"))
                                && node
                                    .value()
                                    .attr("integrity")
                                    .is_none_or(|s| crate::csp::integrity_matches(s, body))
                        }) {
                            sheet.add(content);
                        }
                    }
                    if requested.len() < 32 {
                        requested.push(Resource {
                            target: href.into(),
                            script: false,
                            nonce: node.value().attr("nonce").map(str::to_owned),
                            integrity: node.value().attr("integrity").map(str::to_owned),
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
                        });
                    }
                }
            }
            _ => {}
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
        left: 0,
        space: false,
        visited: 0,
        painting: true,
        sheet: std::rc::Rc::new(sheet),
        style: TextStyle::default(),
        policy,
    };
    layout.walk(document.tree.root(), 0, &crate::css::Style::default())?;
    layout.boundary()?;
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
    layout.page.validate()?;
    Ok(layout.page)
}
#[cfg(test)]
mod tests {
    use super::*;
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
