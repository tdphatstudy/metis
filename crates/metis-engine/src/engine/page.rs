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
    /// What the page wrote to its console, for F8 and `--trace`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub console: Vec<String>,
    /// Milliseconds the worker spent starting the page's scripts and laying it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timing: Option<(u32, u32)>,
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
    /// Scripts ran out of heap, or were stopped at a limit. This is never authority to request an address.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub script_failed: bool,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub popup: Option<Popup>,
    /// Pictures a script waits for, by node and source. It stays with the renderer.
    #[serde(skip)]
    pub awaited: Vec<(usize, String)>,
    /// Where elements are, for the scripts of the page. It stays in the worker.
    #[serde(skip)]
    pub places: Vec<ElementBox>,
    /// A script listens for scrolling: the page is told where the reader is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follows_scroll: bool,
}

/// The box of an element, in cells from the top left corner of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElementBox {
    pub node: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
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
    /// A line down the page: one column, all of it the one side that is drawn.
    pub(super) fn upright(&self) -> bool {
        self.width == 1 && self.sides.each_ref().map(|side| side.cells()) == [0, 0, 0, 1]
    }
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
    /// The cells kept free for the player, as for a picture.
    #[serde(default)]
    pub column: usize,
    #[serde(default)]
    pub width: usize,
    #[serde(default)]
    pub height: usize,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Image {
    pub target: String,
    pub label: String,
    pub line: usize,
    /// The cells kept free for it from `line` on; no width means that only its text is shown.
    #[serde(default)]
    pub column: usize,
    #[serde(default)]
    pub width: usize,
    #[serde(default)]
    pub height: usize,
    /// Nothing says how large it is: the box waits for the file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ask: bool,
}
/// Natural sizes in pixels by `src`; a zero size marks a file that cannot be shown.
pub type Pictures = std::collections::HashMap<String, (u32, u32)>;
/// Most cells one picture may reserve, and all of a page together.
const MAX_PICTURE: (usize, usize) = (240, 64);
/// An opaque rectangle over the page: nothing painted before it shows inside.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub line: usize,
    pub column: usize,
    pub width: usize,
    pub height: usize,
    /// How many of the page's rectangles and pictures lie below it.
    pub backgrounds: usize,
    pub borders: usize,
    pub images: usize,
}
/// Rows after the page's own that belong in front of it: an open dialog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Popup {
    pub line: usize,
    pub height: usize,
    pub column: usize,
    pub width: usize,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
impl Resource {
    /// Whether the broker accepts this reference. The page leaves out any other one, so a
    /// single odd tag costs that file and not the whole document.
    pub(super) fn admissible(&self) -> bool {
        std::iter::once(&self.target)
            .chain(&self.nonce)
            .chain(&self.integrity)
            .all(|text| text.len() <= 8192 && !unsafe_text(text))
    }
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
    /// Starts this video of the page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<usize>,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub color: Option<String>,
    pub background: Option<String>,
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strike: bool,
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
        if self.console.len() > CONSOLE_LINES
            || self
                .console
                .iter()
                .any(|line| unsafe_text(line) || line.chars().count() > CONSOLE_WIDTH)
        {
            bail!("Invalid console output");
        }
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
                        && !border.upright()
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
        let inside = |line: usize, column: usize, width: usize, height: usize| {
            line < self.lines.len()
                && height <= self.lines.len() - line
                && column <= MAX_OUTPUT
                && width <= MAX_OUTPUT
        };
        let fits = |line: usize, column: usize, width: usize, height: usize| {
            (width == 0) == (height == 0)
                && width <= MAX_PICTURE.0
                && height <= MAX_PICTURE.1
                && inside(line, column, width, height)
        };
        if self.layers.len() > 64
            || self.layers.iter().any(|layer| {
                layer.width == 0
                    || layer.height == 0
                    || !inside(layer.line, layer.column, layer.width, layer.height)
                    || layer.backgrounds > self.backgrounds.len()
                    || layer.borders > self.borders.len()
                    || layer.images > self.images.len()
            })
        {
            bail!("Invalid layer rectangle");
        }
        if self.popup.as_ref().is_some_and(|popup| {
            popup.width == 0
                || popup.width > MAX_PICTURE.0
                || popup.height == 0
                || !inside(popup.line, popup.column, popup.width, popup.height)
                // Only the pinned rows come after it.
                || popup.line + popup.height != self.dock.unwrap_or(self.lines.len())
        }) {
            bail!("Invalid popup rows");
        }
        if self
            .videos
            .iter()
            .any(|v| !fits(v.line, v.column, v.width, v.height))
            || self
                .images
                .iter()
                .any(|i| !fits(i.line, i.column, i.width, i.height))
        {
            bail!("Invalid picture box");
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
        if self.resources.len() > crate::limits::MOST_FILES
            || self.resources.iter().any(|r| !r.admissible())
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
                    || l.video.is_some_and(|i| i >= self.videos.len())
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
            if !field.admissible() {
                bail!("Invalid form field");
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
