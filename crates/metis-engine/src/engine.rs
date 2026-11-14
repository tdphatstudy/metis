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
            for c in grapheme.chars() {
                self.push(c)?;
            }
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
                    for c in g.chars() {
                        self.push(c)?;
                    }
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
        struct Cell {
            lines: Vec<String>,
            runs: Vec<TextRun>,
            links: Vec<(usize, usize)>,
        }
        let element = ElementRef::wrap(node).expect("table element");
        let selector = Selector::parse("tr").expect("selector");
        let rows: Vec<Vec<_>> = element
            .select(&selector)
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
        self.boundary()?;
        let table_base = self.page.lines.len();
        let left = self.left;
        let limit = self.width;
        let available = limit
            .saturating_sub(left + 3 * (columns - 1))
            .max(columns * 3);
        let mut widths = vec![3usize; columns];
        for row in &rows {
            for (col, cell) in row.iter().enumerate() {
                let text = cell.text().collect::<String>();
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let width = unicode_width::UnicodeWidthStr::width(text.as_str());
                widths[col] = widths[col].max(width.clamp(3, 40));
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
        let mut rendered = Vec::new();
        for row in rows {
            let mut cells = Vec::new();
            for (column, cell) in row.into_iter().enumerate() {
                let first_run = self.page.runs.len();
                let first_link = self.page.links.len();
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
                let links = (first_link..self.page.links.len())
                    .map(|i| (i, self.page.links[i].line.saturating_sub(table_base)))
                    .collect();
                for line in &lines {
                    widths[column] =
                        widths[column].max(unicode_width::UnicodeWidthStr::width(line.as_str()));
                }
                cells.push(Cell { lines, runs, links });
            }
            rendered.push(cells);
        }
        self.left = left;
        self.width = limit;
        self.style = TextStyle::default();
        for row in rendered {
            let base = self.page.lines.len();
            let height = row.iter().map(|c| c.lines.len()).max().unwrap_or(1);
            for cell in &row {
                for &(index, relative) in &cell.links {
                    self.page.links[index].line = base + relative;
                }
            }
            for y in 0..height {
                if self.page.lines.len() >= MAX_LINES {
                    bail!("Table line limit exceeded");
                }
                let mut line = " ".repeat(left);
                for (col, cell) in row.iter().enumerate() {
                    if col > 0 {
                        line.push_str(" | ");
                    }
                    let offset = line.len();
                    let text = cell.lines.get(y).map(String::as_str).unwrap_or("");
                    line.push_str(text);
                    for run in cell.runs.iter().filter(|run| run.line == y) {
                        let mut run = run.clone();
                        run.line = base + y;
                        run.start += offset;
                        run.end += offset;
                        self.page.runs.push(run);
                    }
                    if col + 1 < row.len() {
                        let width = unicode_width::UnicodeWidthStr::width(text);
                        line.extend(std::iter::repeat_n(' ', widths[col].saturating_sub(width)));
                    }
                }
                self.page.lines.push(line);
            }
        }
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
        let mut style = inherited.clone();
        match node.value() {
            Node::Text(t) => {
                self.style = TextStyle {
                    color: inherited.color.clone(),
                    background: inherited.background.clone(),
                    bold: inherited.bold,
                };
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
                self.style = TextStyle {
                    color: style.color.clone(),
                    background: style.background.clone(),
                    bold: style.bold,
                };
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
                block = style.block.unwrap_or(block);
                if block {
                    self.boundary()?;
                    self.blank(style.margin[0])?;
                    let available = old_width.saturating_sub(old_left).max(1);
                    let inset =
                        (style.margin[3] + style.padding[3]).min(available.saturating_sub(1));
                    self.left = old_left + inset;
                    let content = available
                        .saturating_sub(inset + style.margin[1] + style.padding[1])
                        .max(1);
                    let mut width = style.width.map(|w| w.resolve(content)).unwrap_or(content);
                    if let Some(max) = style.max_width {
                        width = width.min(max.resolve(content));
                    }
                    if let Some(min) = style.min_width {
                        width = width.max(min.resolve(content));
                    }
                    self.width = self.left + width.clamp(1, content);
                    for _ in 0..style.padding[0] {
                        self.flush()?;
                    }
                    content_start = self.page.lines.len();
                }

                if tag == "form" && self.page.forms.len() < 64 {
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
                if tag == "img" {
                    self.normal(el.attr("alt").unwrap_or("[image]"))?;
                }
                if tag == "input" && el.attr("type") != Some("hidden") {
                    self.normal("[input]")?;
                }
                if tag == "button" && el.attr("disabled").is_none() {
                    if let Some(id) = el.attr("data-metis-node-id").and_then(|s| s.parse().ok()) {
                        self.page.links.push(Link {
                            target: "Button".into(),
                            line: self.page.lines.len(),
                            form: None,
                            node_id: Some(id),
                            click_only: true,
                        });
                        self.normal(&format!("[{}]", self.page.links.len()))?;
                    }
                }
                if tag == "a" {
                    if let Some(target) = el.attr("href").filter(|s| s.len() <= 8192) {
                        self.page.links.push(Link {
                            target: safe_text(target).replace(['\n', '\t'], ""),
                            line: self.page.lines.len(),
                            form: None,
                            node_id: el.attr("data-metis-node-id").and_then(|s| s.parse().ok()),
                            click_only: false,
                        });
                        self.normal(&format!("[{}]", self.page.links.len()))?;
                    }
                }
            }
            _ => {}
        }
        let table = ElementRef::wrap(node).is_some_and(|e| e.value().name() == "table");
        if !table || !self.table(node, &style, depth + 1)? {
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
            for _ in 0..style.padding[2] {
                self.flush()?;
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
        .next()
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
            document.select(&s).next().map(|e| {
                safe_text(&e.text().collect::<String>())
                    .replace(['\n', '\t'], " ")
                    .chars()
                    .take(512)
                    .collect()
            })
        })
        .unwrap_or_default();
    let has_script = document
        .tree
        .nodes()
        .any(|n| ElementRef::wrap(n).is_some_and(|e| e.value().name() == "script"));
    let mut sheet = crate::css::Sheet::default();
    let mut requested = Vec::new();
    for node in
        document.select(&Selector::parse("style,link,script[src]").expect("static selector"))
    {
        match node.value().name() {
            "style" => {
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
                            node.value()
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
