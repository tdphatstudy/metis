//! The bounded page snapshot sent to the broker, and its validation.
use super::*;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Page {
    pub version: u32,
    pub title: String,
    pub lines: Vec<String>,
    /// Sorted, unique rendered rows with a visible HTML or ARIA heading.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headings: Vec<usize>,
    /// Row where the first visible `main` landmark starts, to jump past menus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main: Option<usize>,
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
    /// A worker diagnostic. This is never authority to request an address.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub script_heap_exhausted: bool,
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
        if self.main.is_some_and(|row| row >= self.lines.len()) {
            bail!("Invalid main content row");
        }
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
