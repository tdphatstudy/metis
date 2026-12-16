//! Deliberately bounded CSS subset; unsupported rules retain readable flow layout.
mod shadow;
use scraper::{ElementRef, Selector};
use serde::{Deserialize, Serialize};
pub(crate) use shadow::Context as ShadowContext;
use std::collections::HashMap;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub hidden: bool,
    pub invisible: bool,
    pub block: Option<bool>,
    pub white_space: WhiteSpace,
    /// `white-space: nowrap` (inherited): a flex or grid item keeps its text on one line when
    /// the row has room, instead of being squeezed until its words wrap.
    pub nowrap: bool,
    pub color: Option<String>,
    pub background: Option<String>,
    pub bold: bool,
    /// `list-style: none` (inherited): list items draw no marker.
    pub no_marker: bool,
    pub margin: [usize; 4],
    pub auto_margin_left: bool,
    pub auto_margin_right: bool,
    pub padding: [usize; 4],
    pub borders: [BorderSide; 4],
    pub border_box: bool,
    pub width: Option<Length>,
    pub min_width: Option<Length>,
    pub max_width: Option<Length>,
    pub height: Option<usize>,
    pub columns: Option<Vec<Track>>,
    /// `grid-template-areas`: one list of area names per row (`.` marks an empty cell).
    pub grid_areas: Vec<Vec<String>>,
    /// `grid-area: name` of a grid item.
    pub grid_area: Option<String>,
    pub flex: bool,
    pub flex_grow: f32,
    /// `None` is the CSS initial value of 1.
    pub flex_shrink: Option<f32>,
    /// `None` is `auto`.
    pub flex_basis: Option<Length>,
    pub flex_wrap: bool,
    pub justify: Justify,
    pub grid: bool,
    pub align_items: Align,
    pub align_self: Option<Align>,
    /// `flex-direction: row-reverse`.
    pub reverse: bool,
    pub order: i32,
    /// Columns this grid item spans; `0` is the default of one, `usize::MAX` is `1 / -1`.
    pub grid_span: usize,
    /// Explicit grid lines of `grid-column` (`0` when not given; negatives count from the end).
    pub grid_start: i32,
    pub grid_end: i32,
    pub positioned_outside_flow: bool,
    /// `float`: 0 none, 1 left, 2 right. Runs of floats are laid out as a row.
    pub float_side: u8,
    /// `inline-flex` or `inline-grid`: neighbours share a row while they fit.
    pub inline_box: bool,
    /// `position: fixed` pinned to the top edge (a `top` offset and no `bottom`).
    pub fixed: bool,
    pub has_top: bool,
    pub has_bottom: bool,
    pub has_left: bool,
    pub has_right: bool,
    pub column_gap: usize,
    pub row_gap: usize,
    pub variables: std::sync::Arc<std::collections::BTreeMap<String, Option<String>>>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Center,
    End,
}
fn align(value: &str) -> Option<Align> {
    Some(match value {
        "center" => Align::Center,
        "flex-end" | "end" | "self-end" | "bottom" => Align::End,
        "flex-start" | "start" | "self-start" | "baseline" | "first baseline" => Align::Start,
        "stretch" | "normal" => Align::Stretch,
        _ => return None,
    })
}
/// The quoted rows of `grid-template-areas`, at most 32 by 32.
fn area_rows(value: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut rest = value;
    while let Some(open) = rest.find(['"', '\'']) {
        let quote = rest[open..].chars().next().unwrap_or('"');
        let Some(close) = rest[open + 1..].find(quote) else {
            break;
        };
        let names: Vec<String> = rest[open + 1..open + 1 + close]
            .split_whitespace()
            .take(32)
            .map(str::to_string)
            .collect();
        if !names.is_empty() {
            rows.push(names);
        }
        rest = &rest[open + close + 2..];
        if rows.len() >= 32 {
            break;
        }
    }
    rows
}

/// A numeric grid line (`2`, `-2`); `0` for `auto`, `span n` or anything else.
fn grid_line(text: &str) -> i32 {
    text.trim().parse::<i32>().unwrap_or(0).clamp(-256, 256)
}
/// `grid-column` forms that only widen an item: `span 2`, `1 / span 2`,
/// `1 / -1`, `2 / 4`. Explicit start lines are not honored.
fn grid_span(value: &str) -> Option<usize> {
    let span = |text: &str| -> Option<usize> {
        text.trim()
            .strip_prefix("span")?
            .trim()
            .parse::<usize>()
            .ok()
            .map(|n| n.clamp(1, 64))
    };
    match value.split_once('/') {
        None => span(value),
        Some((start, end)) => {
            let (start, end) = (start.trim(), end.trim());
            if let Some(n) = span(end) {
                Some(n)
            } else if end == "-1" {
                Some(usize::MAX)
            } else {
                let (a, b) = (start.parse::<i32>().ok()?, end.parse::<i32>().ok()?);
                (b > a).then(|| ((b - a) as usize).clamp(1, 64))
            }
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    Between,
    Around,
    Evenly,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum WhiteSpace {
    #[default]
    Normal,
    Preserve,
    /// `pre-wrap`: spaces and line breaks are kept, long lines still wrap.
    PreserveWrap,
    PreserveLines,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BorderStyle {
    #[default]
    None,
    Hidden,
    Solid,
    Dashed,
    Dotted,
    Double,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BorderSide {
    pub width: usize,
    pub style: BorderStyle,
    pub color: Option<String>,
}
impl Default for BorderSide {
    fn default() -> Self {
        Self {
            width: 1,
            style: BorderStyle::None,
            color: None,
        }
    }
}
impl BorderSide {
    pub fn cells(&self) -> usize {
        if matches!(self.style, BorderStyle::None | BorderStyle::Hidden) {
            0
        } else {
            self.width
        }
    }
}
fn border_style(value: &str) -> Option<BorderStyle> {
    Some(match value {
        "none" => BorderStyle::None,
        "hidden" => BorderStyle::Hidden,
        "solid" => BorderStyle::Solid,
        "dashed" => BorderStyle::Dashed,
        "dotted" => BorderStyle::Dotted,
        "double" => BorderStyle::Double,
        _ => return None,
    })
}
fn border_width(value: &str, vertical: bool) -> Option<usize> {
    match value {
        "thin" | "medium" | "thick" => Some(1),
        _ => match length(value, vertical)? {
            Length::Cells(n) => Some(n.min(3)),
            _ => None,
        },
    }
}
/// Carousel clones and `aria-hidden` copies of the sibling just before them: elements that exist
/// only so a slider can loop or a heading can be overlaid, and would print the same words twice.
fn is_decorative_copy(element: ElementRef<'_>) -> bool {
    let cloned = element.value().attr("class").is_some_and(|class| {
        class.split_whitespace().any(|token| {
            matches!(
                token,
                "cloned" | "slick-cloned" | "swiper-slide-duplicate" | "carousel-clone"
            )
        })
    });
    if cloned {
        return true;
    }
    if element.value().attr("aria-hidden") != Some("true") {
        return false;
    }
    // Words and image descriptions, in order: what the element would show.
    let signature = |e: ElementRef<'_>| {
        let mut parts = vec![crate::html_tree::text(e)];
        for node in e.descendants().take(400) {
            if let Some(alt) = ElementRef::wrap(node).and_then(|d| d.value().attr("alt")) {
                parts.push(alt.to_string());
            }
        }
        parts
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let own = signature(element);
    if own.chars().count() < 12 {
        return false;
    }
    element
        .prev_siblings()
        .find_map(ElementRef::wrap)
        .is_some_and(|previous| signature(previous) == own)
}

/// A row of labels further down a card that is one big link (location, job type and salary
/// under the job title). The link's number is already beside the title, so the row can keep
/// its layout; as inline content its block children would each take a line.
fn is_row_in_card(element: ElementRef<'_>) -> bool {
    let labels = element
        .children()
        .filter_map(ElementRef::wrap)
        .filter(|child| !crate::html_tree::text(*child).trim().is_empty())
        .take(2)
        .filter(|child| crate::engine::is_block_tag(child.value().name()))
        .count();
    labels == 2
        && element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .find(|link| matches!(link.value().name(), "a" | "button"))
            .is_some_and(|link| {
                link.descendants()
                    .take_while(|node| node.id() != element.id())
                    .any(|node| {
                        node.value()
                            .as_text()
                            .is_some_and(|text| !text.trim().is_empty())
                    })
            })
}

/// An `aria-hidden` thumbnail link next to a normal link with the same `href` (a video card's
/// picture link beside its title link). The twin is the one a keyboard or screen reader reaches.
fn has_visible_twin(element: ElementRef<'_>) -> bool {
    let Some(href) = element.value().attr("href") else {
        return false;
    };
    element
        .next_siblings()
        .chain(element.prev_siblings())
        .filter_map(ElementRef::wrap)
        .any(|sibling| {
            sibling.value().name() == "a"
                && sibling.value().attr("href") == Some(href)
                && sibling.value().attr("aria-hidden") != Some("true")
        })
}

/// A control with at most a short line of visible text (a chat launcher, "back to top"), as opposed
/// to a banner or panel. Subtrees marked `hidden` and non-rendered elements do not count.
pub(crate) fn is_launcher(element: ElementRef<'_>) -> bool {
    let mut letters = 0usize;
    let mut stack: Vec<ego_tree::NodeRef<'_, scraper::Node>> = element.children().collect();
    while let Some(node) = stack.pop() {
        match node.value() {
            scraper::Node::Text(text) => {
                letters += text.trim().chars().count();
                if letters > 80 {
                    return false;
                }
            }
            scraper::Node::Element(el)
                if el.attr("hidden").is_none()
                    && !matches!(el.name(), "script" | "style" | "template" | "noscript") =>
            {
                stack.extend(node.children());
            }
            _ => {}
        }
    }
    true
}

/// A positioned box parked outside the screen: an off-canvas drawer (`transform: translateX(100%)`)
/// or a skip-link style hide (`left: -9999px`). Scripts slide these in; a terminal has no screen
/// edge to slide them over, so printing them would put a hidden menu in the middle of the page.
fn is_offscreen(values: &HashMap<String, String>) -> bool {
    let positioned = values
        .get("position")
        .is_some_and(|p| p == "fixed" || p == "absolute");
    if !positioned {
        return false;
    }
    let far = |value: &str| {
        let value = value.trim();
        if let Some(percent) = value.strip_suffix('%') {
            return percent.trim().parse::<f32>().is_ok_and(|n| n <= -100.0);
        }
        value
            .strip_suffix("px")
            .and_then(|n| n.trim().parse::<f32>().ok())
            .is_some_and(|n| n <= -1000.0)
    };
    if ["left", "top"]
        .iter()
        .any(|side| values.get(*side).is_some_and(|v| far(v)))
    {
        return true;
    }
    // translateX(100%) / translate(-100%, 0) / translate3d(100%, 0, 0): a full-size shove either way.
    values.get("transform").is_some_and(|value| {
        let lower = value.to_ascii_lowercase();
        let Some(open) = lower.find("translate") else {
            return false;
        };
        let Some(args) = lower[open..]
            .split_once('(')
            .and_then(|(_, rest)| rest.split_once(')'))
        else {
            return false;
        };
        args.0.split(',').take(2).any(|first| {
            let first = first.trim();
            first
                .strip_suffix('%')
                .and_then(|n| n.trim().parse::<f32>().ok())
                .is_some_and(|n| n.abs() >= 100.0)
                || first
                    .strip_suffix("px")
                    .and_then(|n| n.trim().parse::<f32>().ok())
                    .is_some_and(|n| n.abs() >= 1000.0)
        })
    })
}

/// Whether the first family of a `font-family` list is an icon font.
fn icon_font(value: &str) -> bool {
    let first = value
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(['"', '\''])
        .to_ascii_lowercase();
    first.ends_with("icons")
        || first.ends_with("icon")
        || first.contains("material symbols")
        || first.contains("font awesome")
        || first.contains("fontawesome")
        || first.contains("glyphicon")
        || first.contains("symbols outlined")
}

fn border_color(value: &str) -> bool {
    matches!(value, "currentcolor" | "transparent") || crate::colors::rgb(value).is_some()
}
fn border_component(component: &str, value: &str) -> bool {
    match component {
        "width" => border_width(value, false).is_some(),
        "style" => border_style(value).is_some(),
        "color" => border_color(value),
        _ => false,
    }
}
fn border_words(value: &str) -> Vec<&str> {
    let mut depth = 0usize;
    let mut start = 0;
    let mut parts = Vec::new();
    for (index, ch) in value.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if ch.is_ascii_whitespace() && depth == 0 {
            if start < index {
                parts.push(&value[start..index]);
            }
            start = index + ch.len_utf8();
        }
    }
    if start < value.len() {
        parts.push(&value[start..]);
    }
    parts
}
fn border_shorthand(value: &str) -> Option<[String; 3]> {
    let mut components: [Option<String>; 3] = Default::default();
    for part in border_words(value) {
        let component = if border_width(part, false).is_some() {
            0
        } else if border_style(part).is_some() {
            1
        } else if border_color(part) {
            2
        } else {
            return None;
        };
        if components[component].replace(part.into()).is_some() {
            return None;
        }
    }
    if components.iter().all(Option::is_none) {
        return None;
    }
    let defaults = ["medium", "none", "currentcolor"];
    Some(std::array::from_fn(|index| {
        components[index]
            .clone()
            .unwrap_or_else(|| defaults[index].into())
    }))
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    Fixed(Length),
    Fraction(usize),
    /// `repeat(auto-fit | auto-fill, minmax(<min>, 1fr))`: as many equal tracks as fit.
    Auto(Length),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Cells(usize),
    Percent(usize),
    /// `calc(<percent> + <cells>)` with either term possibly negative.
    Mixed {
        percent: i32,
        cells: i32,
    },
}
impl Length {
    pub fn resolve(self, available: usize) -> usize {
        match self {
            Self::Cells(n) => n,
            Self::Percent(p) => available.saturating_mul(p) / 100,
            Self::Mixed { percent, cells } => {
                let base = (available as i64 * i64::from(percent) / 100) + i64::from(cells);
                base.clamp(0, 100_000) as usize
            }
        }
    }
}
fn length(value: &str, vertical: bool) -> Option<Length> {
    length_with(value, vertical, 1.0)
}
/// Like `length`, for the sizes of boxes and tracks: there an em is the 1.6 columns that a 16px
/// em measures against the 10px columns `px` uses, so `20rem` and `320px` agree. Spacing
/// (padding, margins, gaps) keeps an em as one column, since width is the scarce resource.
fn box_length(value: &str) -> Option<Length> {
    length_with(value, false, 1.6)
}
fn length_with(value: &str, vertical: bool, em_columns: f32) -> Option<Length> {
    let value = value.trim();
    if value == "0" {
        return Some(Length::Cells(0));
    }
    if let Some(inner) = value
        .strip_prefix("calc(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return calc(inner, vertical);
    }
    if let Some(p) = value.strip_suffix('%') {
        let n = p.parse::<f32>().ok()?;
        if !n.is_finite() || n < 0.0 {
            return None;
        }
        return Some(Length::Percent((n.round() as usize).min(1000)));
    }
    if let Some(number) = value.strip_suffix("vw") {
        let n = number.parse::<f32>().ok()?;
        if !n.is_finite() || n < 0.0 {
            return None;
        }
        return Some(Length::Percent((n.round() as usize).min(1000)));
    }
    for (suffix, scale) in [
        ("px", if vertical { 16.0 } else { 10.0 }),
        ("rem", if vertical { 1.0 } else { 1.0 / em_columns }),
        ("em", if vertical { 1.0 } else { 1.0 / em_columns }),
        ("ch", 1.0),
    ] {
        if let Some(number) = value.strip_suffix(suffix) {
            let n = number.parse::<f32>().ok()?;
            if !n.is_finite() || n < 0.0 {
                return None;
            }
            return Some(Length::Cells((n / scale).ceil().min(240.0) as usize));
        }
    }
    None
}
/// Sums percentage (or viewport-width) and absolute terms joined by `+` or `-`.
fn calc(expression: &str, vertical: bool) -> Option<Length> {
    let mut percent = 0i32;
    let mut cells = 0i32;
    let mut sign = 1i32;
    let mut terms = 0;
    for token in expression.split_whitespace() {
        match token {
            "+" => sign = 1,
            "-" => sign = -1,
            term => {
                match length(term, vertical)? {
                    Length::Percent(p) => percent += sign * p as i32,
                    Length::Cells(n) => cells += sign * n as i32,
                    Length::Mixed { .. } => return None,
                }
                sign = 1;
                terms += 1;
            }
        }
        if terms > 8 {
            return None;
        }
    }
    (terms > 0).then_some(Length::Mixed { percent, cells })
}
/// Most blank rows one margin, padding or height may add. Past a few rows a
/// terminal page is just scrolling through nothing.
const VERTICAL_SPACING_CAP: usize = 3;
fn spacing(value: &str, vertical: bool) -> Option<usize> {
    spacing_capped(value, vertical, VERTICAL_SPACING_CAP)
}
/// Like `spacing` with an explicit row cap: a box height may be taller than a gutter.
fn spacing_capped(value: &str, vertical: bool, cap: usize) -> Option<usize> {
    // A terminal row is two to three times a pixel line, so rounding up would
    // inflate every 16px gutter to two blank rows; round to the nearest row.
    if vertical {
        let trimmed = value.trim();
        if let Some(em) = trimmed
            .strip_suffix("rem")
            .or_else(|| trimmed.strip_suffix("em"))
        {
            let n = em
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0)?;
            // One em is one row of text; a half-em gap is not worth a blank row.
            return Some(((n * 0.7).round() as usize).min(cap));
        }
        if let Some(px) = value.trim().strip_suffix("px") {
            let n = px
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0)?;
            return Some(((n / 24.0).round() as usize).min(cap));
        }
    }
    match length(value, vertical)? {
        Length::Cells(n) => Some(n.min(if vertical { cap } else { 120 })),
        _ => None,
    }
}
#[cfg(test)]
pub fn flex_grow_for_test(value: &str) -> Option<f32> {
    flex_parts(value)?[0].parse().ok()
}
/// The `flex` shorthand as its grow, shrink and basis longhands.
fn flex_parts(value: &str) -> Option<[String; 3]> {
    let parts = |grow: &str, shrink: &str, basis: &str| {
        Some([grow.to_owned(), shrink.to_owned(), basis.to_owned()])
    };
    match value.trim() {
        "none" => return parts("0", "0", "auto"),
        "auto" => return parts("1", "1", "auto"),
        "initial" => return parts("0", "1", "auto"),
        _ => {}
    }
    let tokens: Vec<&str> = value.split_whitespace().collect();
    let number = |token: &&&str| {
        token
            .parse::<f32>()
            .is_ok_and(|n| n.is_finite() && n >= 0.0)
    };
    // Omitted `flex-grow` and `flex-shrink` default to 1 in the shorthand, so a
    // lone `flex: 300px` is `1 1 300px`.
    let grow = tokens.first().filter(number);
    let shrink = tokens
        .get(1)
        .filter(|token| grow.is_some() && number(token));
    let used = usize::from(grow.is_some()) + usize::from(shrink.is_some());
    let basis = match tokens.get(used) {
        Some(token) if matches!(*token, "auto" | "content") => "auto",
        Some(token) => {
            box_length(token)?;
            token
        }
        // A bare number leaves a zero basis, as in `flex: 1`.
        None => "0px",
    };
    if tokens.is_empty() || tokens.len() > used + 1 {
        return None;
    }
    parts(grow.unwrap_or(&"1"), shrink.unwrap_or(&"1"), basis)
}
fn tracks(value: &str) -> Option<Vec<Track>> {
    let value = value.trim();
    if let Some(arguments) = value
        .strip_prefix("repeat(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let (count, track) = arguments.split_once(',')?;
        if matches!(count.trim(), "auto-fit" | "auto-fill") {
            let track = track.trim();
            let minimum = match track
                .strip_prefix("minmax(")
                .and_then(|s| s.strip_suffix(')'))
            {
                Some(inner) => inner.split_once(',')?.0.trim(),
                None => track,
            };
            return Some(vec![Track::Auto(box_length(minimum)?)]);
        }
        let count = count.trim().parse::<usize>().ok()?.clamp(1, 16);
        let parsed = tracks(track)?;
        if parsed.iter().any(|t| matches!(t, Track::Auto(_))) {
            return None;
        }
        return Some(parsed.into_iter().cycle().take(count).collect());
    }
    let mut result = Vec::new();
    let mut nesting = 0usize;
    let mut start = 0;
    let mut parts = Vec::new();
    for (i, c) in value.char_indices() {
        if c == '(' {
            nesting += 1;
        }
        if c == ')' {
            nesting = nesting.saturating_sub(1);
        }
        if c.is_whitespace() && nesting == 0 {
            if start < i {
                parts.push(&value[start..i]);
            }
            start = i + c.len_utf8();
        }
    }
    if start < value.len() {
        parts.push(&value[start..]);
    }
    for mut part in parts.into_iter().take(16) {
        if let Some(inner) = part
            .strip_prefix("minmax(")
            .and_then(|s| s.strip_suffix(')'))
        {
            part = inner.split_once(',')?.1.trim();
        }
        result.push(if let Some(fraction) = part.strip_suffix("fr") {
            Track::Fraction(fraction.parse::<usize>().ok()?.clamp(1, 100))
        } else if matches!(part, "auto" | "min-content" | "max-content") {
            Track::Fraction(1)
        } else {
            Track::Fixed(box_length(part)?)
        });
    }
    (!result.is_empty()).then_some(result)
}
#[derive(Clone)]
struct Rule {
    /// Declared inside `@layer`; loses to unlayered rules of any specificity.
    layered: bool,
    selector: Selector,
    specificity: u32,
    declarations: Vec<(String, Value, bool)>,
}
/// Largest single stylesheet and total rule count. Real sites ship megabytes of
/// CSS; matching stays cheap because rules are looked up by their rightmost
/// compound (id, class or tag) instead of being tried one by one.
const MAX_SHEET_BYTES: usize = 4_000_000;
pub(crate) const MAX_RULES: usize = 60_000;
#[derive(Clone, Default)]
struct RuleIndex {
    ids: HashMap<String, Vec<usize>>,
    classes: HashMap<String, Vec<usize>>,
    tags: HashMap<String, Vec<usize>>,
    attributes: HashMap<String, Vec<usize>>,
    /// Rules whose rightmost compound has no id, class or tag to key on.
    other: Vec<usize>,
    boundary: Vec<(usize, shadow::Boundary)>,
}
/// The part of a selector's rightmost compound every matching element must
/// carry: `(kind, name)` with kind `#`, `.` or `t`; `None` when there is none.
/// A static page is never focused, active or hovered, so negations of those
/// states are always true and can be dropped; frameworks use them everywhere
/// (`.sr-only:not(:focus):not(:active)`) and the selector parser rejects the
/// pseudo-classes themselves.
fn static_selector(selector: &str) -> String {
    let mut text = selector.to_owned();
    for state in [
        ":focus-within",
        ":focus-visible",
        ":focus",
        ":active",
        ":hover",
        ":visited",
    ] {
        text = text.replace(&format!(":not({state})"), "");
    }
    text
}
fn rule_key(selector: &str) -> Option<(char, String)> {
    // Skip ambiguous escapes and ignore punctuation inside quoted values.
    if selector.contains('\\') {
        return None;
    }
    let mut quote = None;
    let mut start = 0;
    let (mut round, mut square) = (0usize, 0usize);
    for (index, c) in selector.char_indices() {
        if let Some(delimiter) = quote {
            if c == delimiter {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '(' => round += 1,
            ')' => round = round.saturating_sub(1),
            '[' => square += 1,
            ']' => square = square.saturating_sub(1),
            c if round == 0
                && square == 0
                && (c.is_whitespace() || matches!(c, '>' | '+' | '~')) =>
            {
                start = index + c.len_utf8();
            }
            _ => {}
        }
    }
    let compound = &selector[start..];
    if compound.contains(['\\', '|']) {
        return None;
    }
    // A positive attribute in the rightmost compound is mandatory. Never
    // index an attribute inside a negation, alternative or ancestor.
    if let Some(rest) = compound.strip_prefix('[') {
        let raw = rest.trim_start();
        let name = raw
            .split([']', '=', '~', '^', '$', '*', ' ', '\t', '\n', '\r'])
            .next()?;
        if !name.is_empty()
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        {
            return Some(('[', name.to_ascii_lowercase()));
        }
        return None;
    }
    let (mut tag, mut id, mut class) = (None, None, None);
    let (mut round, mut square) = (0usize, 0usize);
    let name_at = |from: usize| {
        compound[from..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
            .collect::<String>()
    };
    for (index, c) in compound.char_indices() {
        if let Some(delimiter) = quote {
            if c == delimiter {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '(' => round += 1,
            ')' => round = round.saturating_sub(1),
            '[' => square += 1,
            ']' => square = square.saturating_sub(1),
            '#' if round == 0 && square == 0 && id.is_none() => id = Some(name_at(index + 1)),
            '.' if round == 0 && square == 0 && class.is_none() => class = Some(name_at(index + 1)),
            c if index == 0 && (c.is_alphabetic()) => tag = Some(name_at(0)),
            _ => {}
        }
    }
    id.filter(|n| !n.is_empty())
        .map(|n| ('#', n))
        .or_else(|| class.filter(|n| !n.is_empty()).map(|n| ('.', n)))
        .or_else(|| {
            tag.filter(|n| !n.is_empty())
                .map(|n| ('t', n.to_ascii_lowercase()))
        })
}
#[derive(Clone)]
pub struct Sheet {
    rules: Vec<Rule>,
    index: RuleIndex,
    columns: usize,
}
impl Default for Sheet {
    fn default() -> Self {
        Self::new(80)
    }
}
#[derive(Clone)]
enum Value {
    Direct(String),
    Side(String, usize),
    Gap(String, usize),
    Flex(String, usize),
    Background(String),
    Border(String, usize),
    BorderSides(String, usize, &'static str),
}
impl Value {
    fn raw(&self) -> &str {
        match self {
            Self::Direct(v)
            | Self::Side(v, _)
            | Self::Gap(v, _)
            | Self::Flex(v, _)
            | Self::Background(v)
            | Self::Border(v, _)
            | Self::BorderSides(v, _, _) => v,
        }
    }
    fn compute(&self, variables: &crate::css_variables::Computed) -> Option<String> {
        let value = if self.raw().to_ascii_lowercase().contains("var(") {
            let substituted = crate::css_variables::resolve(self.raw(), variables)?;
            crate::css_rules::value(&substituted)?.to_ascii_lowercase()
        } else {
            self.raw().to_ascii_lowercase()
        };
        match self {
            Self::Direct(_) => Some(value),
            Self::Border(_, component) => Some(border_shorthand(&value)?[*component].clone()),
            Self::BorderSides(_, side, component) => {
                let words = border_words(&value);
                if !words.iter().all(|word| border_component(component, word)) {
                    return None;
                }
                let sides = match words.as_slice() {
                    [a] => [*a, *a, *a, *a],
                    [a, b] => [*a, *b, *a, *b],
                    [a, b, c] => [*a, *b, *c, *b],
                    [a, b, c, d] => [*a, *b, *c, *d],
                    _ => return None,
                };
                Some(sides[*side].into())
            }
            Self::Flex(_, part) => Some(flex_parts(&value)?[*part].clone()),
            Self::Background(_) => crate::colors::first_color(&value),
            Self::Side(_, side) => {
                let words: Vec<_> = value.split_whitespace().collect();
                let sides = match words.as_slice() {
                    [a] => [*a, *a, *a, *a],
                    [a, b] => [*a, *b, *a, *b],
                    [a, b, c] => [*a, *b, *c, *b],
                    [a, b, c, d] => [*a, *b, *c, *d],
                    _ => return None,
                };
                Some(sides[*side].into())
            }
            Self::Gap(_, side) => {
                let words: Vec<_> = value.split_whitespace().collect();
                match words.as_slice() {
                    [a] => Some((*a).into()),
                    [a, b] => Some(if *side == 0 { *a } else { *b }.into()),
                    _ => None,
                }
            }
        }
    }
}
fn valid_keyword(name: &str, value: &str) -> bool {
    match name {
        "position" => matches!(
            value,
            "static"
                | "relative"
                | "sticky"
                | "absolute"
                | "fixed"
                | "inherit"
                | "initial"
                | "unset"
                | "revert"
                | "revert-layer"
        ),
        "display" => matches!(
            value,
            "none"
                | "contents"
                | "block"
                | "inline"
                | "flow-root"
                | "inline-block"
                | "list-item"
                | "flex"
                | "inline-flex"
                | "grid"
                | "inline-grid"
                | "table"
                | "inline-table"
                | "table-row-group"
                | "table-header-group"
                | "table-footer-group"
                | "table-row"
                | "table-cell"
                | "table-column-group"
                | "table-column"
                | "table-caption"
                | "ruby"
                | "ruby-base"
                | "ruby-text"
                | "ruby-base-container"
                | "ruby-text-container"
                | "inherit"
                | "initial"
                | "unset"
                | "revert"
                | "revert-layer"
                | "block flow"
                | "inline flow"
                | "block flow-root"
                | "inline flow-root"
                | "block flex"
                | "inline flex"
                | "block grid"
                | "inline grid"
                | "block table"
                | "inline table"
        ),
        "box-sizing" => matches!(
            value,
            "content-box" | "border-box" | "inherit" | "initial" | "unset"
        ),
        "visibility" => matches!(
            value,
            "visible" | "hidden" | "collapse" | "inherit" | "initial" | "unset"
        ),
        "white-space" => matches!(
            value,
            "normal"
                | "nowrap"
                | "pre"
                | "pre-wrap"
                | "pre-line"
                | "break-spaces"
                | "inherit"
                | "initial"
                | "unset"
        ),
        _ => true,
    }
}
fn declarations(text: &str) -> Vec<(String, Value, bool)> {
    let mut result = Vec::new();
    for (name, value, important) in crate::css_rules::declarations(text) {
        if value.to_ascii_lowercase().contains("var(") && !crate::css_variables::valid(&value) {
            continue;
        }
        if name.starts_with("--") && name.len() > 2 {
            result.push((name, Value::Direct(value), important));
            continue;
        }
        let name = name.to_ascii_lowercase();
        if name == "border"
            || ["top", "right", "bottom", "left"]
                .iter()
                .any(|side| name == format!("border-{side}"))
        {
            if !value.to_ascii_lowercase().contains("var(")
                && border_shorthand(&value.to_ascii_lowercase()).is_none()
            {
                continue;
            }
            for side in ["top", "right", "bottom", "left"] {
                if name != "border" && name != format!("border-{side}") {
                    continue;
                }
                for (index, component) in ["width", "style", "color"].iter().enumerate() {
                    result.push((
                        format!("border-{side}-{component}"),
                        Value::Border(value.clone(), index),
                        important,
                    ));
                }
            }
            continue;
        }
        if let Some(component) = name
            .strip_prefix("border-")
            .filter(|part| matches!(*part, "width" | "style" | "color"))
        {
            let component = match component {
                "width" => "width",
                "style" => "style",
                _ => "color",
            };
            if !value.to_ascii_lowercase().contains("var(") {
                let lower = value.to_ascii_lowercase();
                let parts = border_words(&lower);
                if parts.is_empty()
                    || parts.len() > 4
                    || !parts.iter().all(|word| border_component(component, word))
                {
                    continue;
                }
            }
            for (side, name) in ["top", "right", "bottom", "left"].iter().enumerate() {
                result.push((
                    format!("border-{name}-{component}"),
                    Value::BorderSides(value.clone(), side, component),
                    important,
                ));
            }
            continue;
        }
        if name.starts_with("border-")
            && ["width", "style", "color"]
                .iter()
                .any(|component| name.ends_with(&format!("-{component}")))
        {
            if ["top", "right", "bottom", "left"]
                .iter()
                .any(|side| name.starts_with(&format!("border-{side}-")))
            {
                if !value.to_ascii_lowercase().contains("var(")
                    && !border_component(
                        name.rsplit('-').next().unwrap_or(""),
                        &value.to_ascii_lowercase(),
                    )
                {
                    continue;
                }
                result.push((name, Value::Direct(value), important));
            }
            continue;
        }
        if name == "background" {
            result.push((
                "background-color".into(),
                Value::Background(value),
                important,
            ));
        } else if name == "flex" {
            if !value.to_ascii_lowercase().contains("var(")
                && flex_parts(&value.to_ascii_lowercase()).is_none()
            {
                continue;
            }
            // Longhands, so that a later `flex: none` resets an earlier `flex-basis`.
            for (index, part) in ["grow", "shrink", "basis"].iter().enumerate() {
                result.push((
                    format!("flex-{part}"),
                    Value::Flex(value.clone(), index),
                    important,
                ));
            }
        } else if name == "gap" {
            result.push(("row-gap".into(), Value::Gap(value.clone(), 0), important));
            result.push(("column-gap".into(), Value::Gap(value, 1), important));
        } else if matches!(name.as_str(), "margin" | "padding") {
            for (index, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
                result.push((
                    format!("{name}-{side}"),
                    Value::Side(value.clone(), index),
                    important,
                ));
            }
        } else if matches!(
            name.as_str(),
            "display" | "box-sizing" | "visibility" | "white-space" | "position"
        ) && !value.to_ascii_lowercase().contains("var(")
            && !valid_keyword(
                &name,
                &value
                    .to_ascii_lowercase()
                    .split_ascii_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        {
            continue;
        } else if matches!(
            name.as_str(),
            "display"
                | "visibility"
                | "position"
                | "top"
                | "bottom"
                | "left"
                | "right"
                | "transform"
                | "white-space"
                | "list-style"
                | "list-style-type"
                | "overflow"
                | "overflow-y"
                | "float"
                | "color"
                | "background-color"
                | "background"
                | "grid-template-columns"
                | "grid-template-areas"
                | "grid-template"
                | "grid-area"
                | "align-items"
                | "align-self"
                | "order"
                | "grid-column"
                | "grid-column-start"
                | "grid-column-end"
                | "flex-direction"
                | "flex-flow"
                | "flex"
                | "flex-grow"
                | "flex-shrink"
                | "flex-basis"
                | "flex-wrap"
                | "justify-content"
                | "gap"
                | "column-gap"
                | "row-gap"
                | "font-weight"
                | "font-family"
                | "box-sizing"
                | "width"
                | "min-width"
                | "max-width"
                | "height"
                | "margin-top"
                | "margin-right"
                | "margin-bottom"
                | "margin-left"
                | "padding-top"
                | "padding-right"
                | "padding-bottom"
                | "padding-left"
        ) {
            result.push((name, Value::Direct(value), important));
        }
    }
    result
}
pub(crate) fn specificity(selector: &str) -> u32 {
    let mut ids = 0;
    let mut classes = 0;
    let mut types = 0;
    for token in selector.split_whitespace() {
        ids += token.matches('#').count();
        classes +=
            token.matches('.').count() + token.matches('[').count() + token.matches(':').count();
        if token
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        {
            types += 1;
        }
    }
    ((ids.min(255) as u32) << 16) | ((classes.min(255) as u32) << 8) | (types.min(255) as u32)
}
impl Sheet {
    pub fn new(columns: usize) -> Self {
        Self {
            rules: Vec::new(),
            index: RuleIndex::default(),
            columns: columns.clamp(10, 240),
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
    pub(crate) fn large(&self) -> bool {
        self.rules.len() >= 64
    }
    pub fn matches_media(&self, text: Option<&str>) -> bool {
        text.is_none_or(|text| crate::css_rules::media(text, self.columns))
    }
    pub fn add(&mut self, text: &str) {
        self.add_nested(text, 0, false, MAX_RULES);
    }
    /// Share one rule budget across the component stylesheets on a page.
    pub(crate) fn add_bounded(&mut self, text: &str, remaining: &mut usize) {
        let before = self.rules.len();
        self.add_nested(text, 0, false, before + *remaining);
        *remaining -= self.rules.len() - before;
    }
    fn add_nested(&mut self, text: &str, depth: usize, layered: bool, limit: usize) {
        if text.len() > MAX_SHEET_BYTES || depth >= 16 || self.rules.len() >= limit {
            return;
        }
        for rule in crate::css_rules::rules(text) {
            if rule.media {
                if self.matches_media(Some(&rule.prelude)) {
                    self.add_nested(&rule.body, depth + 1, layered || rule.layer, limit);
                }
                continue;
            }
            for selector in crate::css_rules::selectors(&rule.prelude) {
                if self.rules.len() >= limit {
                    return;
                }
                let selector = static_selector(&selector);
                if let Some((parsed, boundary)) = shadow::Boundary::parse(selector.trim()) {
                    self.index.boundary.push((self.rules.len(), boundary));
                    self.rules.push(Rule {
                        layered,
                        selector: parsed,
                        specificity: specificity(&selector),
                        declarations: declarations(&rule.body),
                    });
                } else if let Ok(parsed) = Selector::parse(selector.trim()) {
                    let at = self.rules.len();
                    match rule_key(selector.trim()) {
                        Some(('[', name)) => {
                            self.index.attributes.entry(name).or_default().push(at)
                        }
                        Some(('#', name)) => self.index.ids.entry(name).or_default().push(at),
                        Some(('.', name)) => self.index.classes.entry(name).or_default().push(at),
                        Some((_, name)) => self.index.tags.entry(name).or_default().push(at),
                        None => self.index.other.push(at),
                    }
                    self.rules.push(Rule {
                        layered,
                        selector: parsed,
                        specificity: specificity(&selector),
                        declarations: declarations(&rule.body),
                    });
                }
            }
        }
    }
    #[cfg(test)]
    pub fn style(&self, element: ElementRef<'_>, parent: &Style) -> Style {
        self.style_allowed(element, parent, true)
    }
    /// True when a rule or inline style could make an element top-fixed.
    pub fn pins_to_top(style: &Style) -> bool {
        style.fixed && style.has_top && !style.has_bottom && !style.hidden
    }
    pub fn style_allowed(
        &self,
        element: ElementRef<'_>,
        parent: &Style,
        inline_allowed: bool,
    ) -> Style {
        self.scoped_style(element, parent, inline_allowed, &[])
    }
    pub(crate) fn scoped_style(
        &self,
        element: ElementRef<'_>,
        parent: &Style,
        inline_allowed: bool,
        contexts: &[(&Self, ShadowContext<'_>)],
    ) -> Style {
        let mut style = self.style_unfiltered(element, parent, inline_allowed, contexts);
        if !style.hidden && is_decorative_copy(element) {
            style.hidden = true;
        }
        // An empty anchor that is both `aria-hidden` and `tabindex=-1` is a card-sized click target
        // that duplicates a real link in the card; nothing in a terminal needs it.
        if element.value().name() == "a"
            && element.value().attr("aria-hidden") == Some("true")
            && element.value().attr("tabindex") == Some("-1")
            && (element.children().next().is_none() || has_visible_twin(element))
        {
            style.hidden = true;
        }
        // A "stretched link" (an empty absolutely positioned anchor covering a card) has no box in
        // a terminal; as a block it would leave its marker alone on a row above the card.
        if element.value().name() == "a"
            && style.positioned_outside_flow
            && style.block != Some(false)
            && !element.descendants().any(|d| {
                d.value()
                    .as_element()
                    .is_some_and(|e| matches!(e.name(), "img" | "svg" | "video"))
                    || d.value().as_text().is_some_and(|t| !t.trim().is_empty())
            })
        {
            style.block = Some(false);
        }
        // A button pinned to the bottom-right corner (a chat launcher, "back to top") floats at
        // the right edge instead of stretching across the row; a terminal has no viewport corner
        // to pin it to, so it sits at the right of where it appears in the page.
        if style.fixed
            && style.has_bottom
            && !style.has_top
            && style.has_right
            && !style.has_left
            && !style.hidden
            && !style.flex
            && !style.grid
            && is_launcher(element)
        {
            style.flex = true;
            style.justify = Justify::End;
        }
        style
    }
    fn style_unfiltered(
        &self,
        element: ElementRef<'_>,
        parent: &Style,
        inline_allowed: bool,
        contexts: &[(&Self, ShadowContext<'_>)],
    ) -> Style {
        let hidden = element.value().attr("hidden");
        let until_found = hidden.is_some_and(|value| value.eq_ignore_ascii_case("until-found"));
        let mut style = Style {
            // UA rules: `[popover]:not(:popover-open)` and a closed `<dialog>` are
            // display:none until an author rule or script says otherwise.
            hidden: hidden.is_some()
                || element.value().attr("popover").is_some()
                || (element.value().name() == "dialog" && element.value().attr("open").is_none()),
            color: parent.color.clone(),
            invisible: parent.invisible,
            no_marker: parent.no_marker,
            bold: parent.bold
                || matches!(
                    element.value().name(),
                    "b" | "strong" | "th" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                ),
            white_space: if element.value().name() == "pre" {
                WhiteSpace::Preserve
            } else {
                parent.white_space
            },
            nowrap: parent.nowrap,
            background: parent.background.clone(),
            ..Style::default()
        };
        let mut values = HashMap::<String, ((bool, u8, u8, u32, usize, usize), Value)>::new();
        let mut apply = |declarations: &[(String, Value, bool)],
                         specificity: u32,
                         order: usize,
                         layered: bool,
                         context: u8| {
            for (index, (name, value, important)) in declarations.iter().enumerate() {
                // Normal declarations: unlayered beats layered. !important reverses it.
                let layer_rank = u8::from(layered == *important);
                let rank = (
                    *important,
                    if *important { 2 - context } else { context },
                    layer_rank,
                    specificity,
                    order,
                    index,
                );
                if values.get(name).is_none_or(|(old, _)| rank >= *old) {
                    values.insert(name.clone(), (rank, value.clone()));
                }
            }
        };
        if !self.rules.is_empty() {
            let mut candidates: Vec<usize> = self.index.other.clone();
            if let Some(id) = element.value().id() {
                candidates.extend(self.index.ids.get(id).into_iter().flatten());
            }
            if !self.index.attributes.is_empty() {
                for (name, _) in element.value().attrs() {
                    candidates.extend(
                        self.index
                            .attributes
                            .get(&name.to_ascii_lowercase())
                            .into_iter()
                            .flatten(),
                    );
                }
            }
            for class in element.value().classes() {
                candidates.extend(self.index.classes.get(class).into_iter().flatten());
            }
            candidates.extend(
                self.index
                    .tags
                    .get(&element.value().name().to_ascii_lowercase())
                    .into_iter()
                    .flatten(),
            );
            candidates.sort_unstable();
            candidates.dedup();
            for order in candidates {
                let rule = &self.rules[order];
                if !rule.declarations.is_empty() && rule.selector.matches(&element) {
                    apply(&rule.declarations, rule.specificity, order, rule.layered, 1);
                }
            }
        }
        for &(sheet, context) in contexts {
            for (index, boundary) in &sheet.index.boundary {
                let rule = &sheet.rules[*index];
                if let Some(rank) = boundary.rank(&rule.selector, element, context) {
                    apply(
                        &rule.declarations,
                        rule.specificity,
                        *index,
                        rule.layered,
                        rank,
                    );
                }
            }
        }
        if let Some(inline) = element.value().attr("style").filter(|_| inline_allowed) {
            apply(&declarations(inline), 1 << 24, self.rules.len(), false, 1);
        }
        // Most elements on a long article have no matching declarations.
        // Inheritance and HTML presentation hints still apply to these nodes.
        if values.is_empty() {
            style.variables = parent.variables.clone();
            return Self::finish_style(element, style, false);
        }
        let own = values
            .iter()
            .filter(|(name, _)| name.starts_with("--"))
            .map(|(name, (_, value))| (name.clone(), value.raw().to_owned()))
            .collect::<std::collections::BTreeMap<_, _>>();
        style.variables = if own.is_empty() {
            parent.variables.clone()
        } else {
            std::sync::Arc::new(crate::css_variables::compute(&parent.variables, &own))
        };
        let values = values
            .into_iter()
            .filter(|(name, _)| !name.starts_with("--"))
            .filter_map(|(name, (_, value))| Some((name, value.compute(&style.variables)?)))
            .collect::<HashMap<_, _>>();
        // The "visually hidden" idiom (absolute, 1px by 1px, clipped) keeps text for
        // screen readers. Cells cannot clip, so a 1px width would stack the label one
        // character per line; lay such text out normally instead.
        let mut values = values;
        let mut visually_hidden_duplicate = false;
        let tiny = |name: &str| {
            values.get(name).is_some_and(|v| {
                let v = v.trim();
                v == "0"
                    || v.strip_suffix("px")
                        .and_then(|n| n.trim().parse::<f32>().ok())
                        .is_some_and(|n| n <= 1.0)
            })
        };
        if values.get("position").is_some_and(|p| p == "absolute")
            && tiny("width")
            && tiny("height")
        {
            values.remove("width");
            values.remove("height");
            // Beside other text in the same parent it is a spoken duplicate
            // ("Fork 16.7k (16.7k)"), which a sighted terminal reader does not need.
            let own = crate::html_tree::text(element).trim().len();
            visually_hidden_duplicate =
                element
                    .parent()
                    .and_then(ElementRef::wrap)
                    .is_some_and(|p| {
                        matches!(
                            p.value().name(),
                            "a" | "button"
                                | "span"
                                | "label"
                                | "li"
                                | "p"
                                | "em"
                                | "strong"
                                | "b"
                                | "i"
                        ) && crate::html_tree::text(p).trim().len() > own
                    });
        }
        // `height: 0` with clipping overflow is the collapsed-dropdown idiom: nothing
        // inside can be seen. A padding-box ratio hack has non-zero padding instead.
        let zero = |name: &str| {
            values.get(name).is_none_or(|v| {
                let v = v.trim();
                v == "0"
                    || v.strip_suffix("px")
                        .or_else(|| v.strip_suffix("rem"))
                        .is_some_and(|n| n.trim().parse::<f32>().is_ok_and(|n| n == 0.0))
            })
        };
        let clips = ["overflow", "overflow-y"].iter().any(|n| {
            values.get(*n).is_some_and(|v| {
                v.split_whitespace()
                    .next_back()
                    .is_some_and(|w| matches!(w, "hidden" | "clip" | "auto" | "scroll"))
            })
        });
        let collapsed = clips
            && values.contains_key("height")
            && zero("height")
            && zero("padding-top")
            && zero("padding-bottom");
        let column = values
            .get("flex-direction")
            .is_some_and(|v| v.starts_with("column"))
            || values.get("flex-flow").is_some_and(|v| {
                v.split_whitespace()
                    .next()
                    .is_some_and(|first| first.starts_with("column"))
            });
        let icons = values.get("font-family").is_some_and(|v| icon_font(v));
        let offscreen = is_offscreen(&values);
        // HashMap order differs per process; some declarations (display, float, width...)
        // interact, so apply them in a fixed order or the same page lays out differently each run.
        let mut ordered: Vec<(String, String)> = values.into_iter().collect();
        ordered.sort();
        for (name, value) in ordered {
            match name.as_str() {
                "display" => {
                    let display = value.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
                    if !until_found
                        && valid_keyword("display", &display)
                        && !matches!(display.as_str(), "revert" | "revert-layer")
                    {
                        style.hidden = display == "none" || display == "inherit" && parent.hidden;
                    }
                    match display.as_str() {
                        "none" => style.hidden = true,
                        "block" | "block flow" | "flow-root" | "block flow-root" | "list-item" => {
                            style.block = Some(true);
                        }
                        "inline" | "inline flow" | "inline-block" | "inline flow-root"
                        | "initial" | "unset" => {
                            style.block = Some(false);
                        }
                        "flex" | "inline-flex" | "block flex" | "inline flex" => {
                            style.flex = true;
                            style.block = Some(true);
                            style.inline_box = display.starts_with("inline");
                        }
                        "grid" | "inline-grid" | "block grid" | "inline grid" => {
                            style.grid = true;
                            style.columns.get_or_insert(vec![Track::Fraction(1)]);
                            style.block = Some(true);
                            style.inline_box = display.starts_with("inline");
                        }
                        _ => {}
                    }
                }
                "visibility" => match value.as_str() {
                    "hidden" | "collapse" => style.invisible = true,
                    "visible" | "initial" => style.invisible = false,
                    "inherit" | "unset" => style.invisible = parent.invisible,
                    _ => {}
                },
                "float" => {
                    style.float_side = match value.as_str() {
                        "left" | "inline-start" => 1,
                        "right" | "inline-end" => 2,
                        _ => 0,
                    };
                }
                "list-style" | "list-style-type" => {
                    let words = value.split_ascii_whitespace().collect::<Vec<_>>();
                    if words.contains(&"none") {
                        style.no_marker = true;
                    } else if !matches!(value.as_str(), "inherit" | "unset") {
                        style.no_marker = false;
                    }
                }
                "white-space" => {
                    style.white_space = match value.as_str() {
                        "pre" => WhiteSpace::Preserve,
                        "pre-wrap" | "break-spaces" => WhiteSpace::PreserveWrap,
                        "pre-line" => WhiteSpace::PreserveLines,
                        "normal" | "nowrap" | "initial" => WhiteSpace::Normal,
                        _ => parent.white_space,
                    };
                    style.nowrap = match value.as_str() {
                        "nowrap" => true,
                        "normal" | "initial" | "pre" | "pre-wrap" | "break-spaces" | "pre-line" => {
                            false
                        }
                        _ => parent.nowrap,
                    };
                }
                "font-weight" => {
                    style.bold = matches!(
                        value.as_str(),
                        "bold" | "bolder" | "600" | "700" | "800" | "900"
                    )
                }
                "box-sizing" => {
                    style.border_box =
                        value == "border-box" || (value == "inherit" && parent.border_box);
                }
                "top" => style.has_top = !matches!(value.as_str(), "auto" | "unset" | "initial"),
                "bottom" => {
                    style.has_bottom = !matches!(value.as_str(), "auto" | "unset" | "initial")
                }
                "left" => style.has_left = !matches!(value.as_str(), "auto" | "unset" | "initial"),
                "right" => {
                    style.has_right = !matches!(value.as_str(), "auto" | "unset" | "initial")
                }
                "position" => {
                    style.fixed = value == "fixed";
                    style.positioned_outside_flow = matches!(value.as_str(), "absolute" | "fixed")
                        || value == "inherit" && parent.positioned_outside_flow;
                }
                "width" => style.width = box_length(&value),
                "min-width" => style.min_width = box_length(&value),
                "max-width" => style.max_width = box_length(&value),
                "height" => style.height = spacing_capped(&value, true, 8),
                "grid-template-columns" => {
                    // An unsupported value keeps the one-column default instead
                    // of erasing it, so later grid layout stays deterministic.
                    if let Some(parsed) = tracks(&value) {
                        style.columns = Some(parsed);
                    }
                }
                "grid-template-areas" => style.grid_areas = area_rows(&value),
                "grid-template" => {
                    // `rows / columns`, where a row may carry an area string.
                    let (rows, columns) = value.split_once('/').unwrap_or((&value, ""));
                    let areas = area_rows(rows);
                    if !areas.is_empty() {
                        style.grid_areas = areas;
                    }
                    if let Some(parsed) = tracks(columns) {
                        style.columns = Some(parsed);
                    }
                }
                "grid-area" if !value.contains('/') => {
                    let name = value.trim();
                    if name != "auto"
                        && name
                            .chars()
                            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
                        && !name.starts_with("span")
                        && name.parse::<i32>().is_err()
                    {
                        style.grid_area = Some(name.to_string());
                    }
                }
                "align-items" => {
                    if let Some(parsed) = align(&value) {
                        style.align_items = parsed;
                    }
                }
                "align-self" => {
                    style.align_self = align(&value);
                }
                "order" => {
                    if let Ok(n) = value.parse::<i32>() {
                        style.order = n.clamp(-1000, 1000);
                    }
                }
                "grid-column" => {
                    if let Some(n) = grid_span(&value) {
                        style.grid_span = n;
                    }
                    let (start, end) = value.split_once('/').unwrap_or((&value, ""));
                    style.grid_start = grid_line(start);
                    style.grid_end = grid_line(end);
                }
                "grid-column-start" | "grid-column-end" => {
                    if let Some(n) = grid_span(&value) {
                        style.grid_span = n;
                    }
                    if name == "grid-column-start" {
                        style.grid_start = grid_line(&value);
                    } else {
                        style.grid_end = grid_line(&value);
                    }
                }
                "flex-direction" if value.starts_with("column") => style.flex = false,
                "flex-direction" => style.reverse = value == "row-reverse",
                "flex-grow" => {
                    if let Some(n) = value
                        .parse::<f32>()
                        .ok()
                        .filter(|n| n.is_finite() && *n >= 0.0)
                    {
                        style.flex_grow = n.min(1000.0);
                    }
                }
                "flex-shrink" => {
                    if let Some(n) = value
                        .parse::<f32>()
                        .ok()
                        .filter(|n| n.is_finite() && *n >= 0.0)
                    {
                        style.flex_shrink = Some(n.min(1000.0));
                    }
                }
                "flex-basis" => match value.as_str() {
                    "auto" | "content" => style.flex_basis = None,
                    other => {
                        if let Some(length) = box_length(other) {
                            style.flex_basis = Some(length);
                        }
                    }
                },
                "flex-wrap" => style.flex_wrap = value.starts_with("wrap"),
                "flex-flow" => {
                    style.reverse = value.split_whitespace().any(|part| part == "row-reverse");
                    style.flex_wrap = value
                        .split_whitespace()
                        .any(|part| part.starts_with("wrap"));
                }
                "justify-content" => {
                    style.justify = match value.as_str() {
                        "center" => Justify::Center,
                        "flex-end" | "end" | "right" => Justify::End,
                        "space-between" => Justify::Between,
                        "space-around" => Justify::Around,
                        "space-evenly" => Justify::Evenly,
                        _ => Justify::Start,
                    };
                }
                "gap" => {
                    let values: Vec<_> = value.split_whitespace().collect();
                    if let Some(first) = values.first() {
                        style.row_gap = spacing(first, true).unwrap_or(0);
                        style.column_gap =
                            spacing(values.get(1).unwrap_or(first), false).unwrap_or(0);
                    }
                }
                "column-gap" => style.column_gap = spacing(&value, false).unwrap_or(0),
                "row-gap" => style.row_gap = spacing(&value, true).unwrap_or(0),
                name if name.starts_with("border-") => {
                    let side = if name.starts_with("border-top-") {
                        0
                    } else if name.starts_with("border-right-") {
                        1
                    } else if name.starts_with("border-bottom-") {
                        2
                    } else {
                        3
                    };
                    if name.ends_with("-width") {
                        if let Some(width) = border_width(&value, side % 2 == 0) {
                            style.borders[side].width = width;
                        }
                    } else if name.ends_with("-style") {
                        if let Some(pattern) = border_style(&value) {
                            style.borders[side].style = pattern;
                        }
                    } else if border_color(&value) {
                        style.borders[side].color = (value != "currentcolor").then_some(value);
                    }
                }
                name if name.starts_with("margin-") || name.starts_with("padding-") => {
                    let side = match name.rsplit('-').next() {
                        Some("top") => 0,
                        Some("right") => 1,
                        Some("bottom") => 2,
                        _ => 3,
                    };
                    if value == "auto" {
                        match name {
                            "margin-left" => style.auto_margin_left = true,
                            "margin-right" => style.auto_margin_right = true,
                            _ => {}
                        }
                    } else if let Some(n) = spacing(&value, side % 2 == 0) {
                        if name.starts_with("margin-") {
                            style.margin[side] = n;
                        } else {
                            style.padding[side] = n;
                        }
                    }
                }
                "color" if crate::colors::rgb(&value).is_some() => {
                    style.color = Some(crate::colors::compact(&value))
                }
                "background-color" if crate::colors::rgb(&value).is_some() => {
                    style.background = Some(crate::colors::compact(&value))
                }
                "background" => {
                    if let Some(color) = crate::colors::first_color(&value) {
                        style.background = Some(color);
                    }
                }
                _ => {}
            }
        }
        // Icon fonts (Material Icons, Font Awesome...) draw glyphs from ligature text such as
        // "arrow_drop_down" that a terminal would print literally.
        if icons || offscreen {
            style.hidden = true;
        }
        if column {
            style.flex = false;
        }
        Self::finish_style(element, style, collapsed || visually_hidden_duplicate)
    }

    fn finish_style(element: ElementRef<'_>, mut style: Style, hide: bool) -> Style {
        if style.width.is_none() {
            if let Some(value) = element.value().attr("width") {
                style.width = length(value, false).or_else(|| {
                    value
                        .parse::<usize>()
                        .ok()
                        .map(|px| Length::Cells(px.div_ceil(8).min(240)))
                });
            }
        }
        // An absolutely positioned box that is not visible (a closed dropdown) takes
        // no space in flow, so there is nothing to reserve rows for.
        // A flex wrapper holding only a short label inside a link or button (the
        // `<a><span class=content>Label</span></a>` pattern) would otherwise push the
        // numbered marker onto a line of its own; lay it out inline instead.
        if (style.flex || style.grid)
            && !style.hidden
            && std::iter::once(element)
                .chain(element.ancestors().filter_map(ElementRef::wrap))
                .any(|a| matches!(a.value().name(), "a" | "button"))
            && crate::html_tree::text(element).trim().len() <= 80
        {
            if is_row_in_card(element) {
                // Padding that keeps labels apart in pixels can round to nothing in cells.
                style.column_gap = style.column_gap.max(1);
            } else {
                style.flex = false;
                style.grid = false;
                style.block = Some(false);
            }
        }
        // A link laid out as a grid (title and blurb placed by grid-column) reads as
        // stacked blocks in a terminal, and then its marker can lead the first block.
        if style.grid
            && !style.flex
            && !style.hidden
            && matches!(element.value().name(), "a" | "button")
        {
            style.grid = false;
            style.block = Some(true);
        }
        // Vector graphics draw nothing in a terminal. A `display:block` reset on every
        // svg (a common CSS base) must not split the line holding its link marker.
        if element.value().name() == "svg" {
            style.block = Some(false);
        }
        // Replaced content paints at most one label row. Padding its box out to the CSS height (a 150px
        // thumbnail, an aspect-ratio frame) would only add blank rows around that one line.
        if matches!(
            element.value().name(),
            "img" | "svg" | "canvas" | "video" | "iframe" | "embed" | "object" | "picture"
        ) {
            style.height = style.height.map(|h| h.min(1));
        }
        // An element with nothing to show (an ad slot, a lazy-load placeholder, a
        // spacer div) keeps at most one row of its CSS padding, margin and height:
        // modern pages are full of them and each would otherwise be a screenful of
        // blank rows.
        let vertical = style.padding[0]
            + style.padding[2]
            + style.margin[0]
            + style.margin[2]
            + style.height.unwrap_or(0);
        if vertical > 1
            && !style.hidden
            && crate::html_tree::text(element).trim().is_empty()
            && !element.descendants().filter_map(ElementRef::wrap).any(|e| {
                matches!(
                    e.value().name(),
                    "a" | "img"
                        | "svg"
                        | "video"
                        | "canvas"
                        | "iframe"
                        | "input"
                        | "button"
                        | "select"
                        | "textarea"
                        | "hr"
                        | "br"
                        | "picture"
                        | "table"
                        | "audio"
                )
            })
            && !matches!(
                element.value().name(),
                "img"
                    | "svg"
                    | "video"
                    | "canvas"
                    | "iframe"
                    | "input"
                    | "button"
                    | "select"
                    | "textarea"
                    | "hr"
                    | "br"
                    | "picture"
                    | "table"
                    | "audio"
            )
        {
            style.padding[0] = 0;
            style.padding[2] = 0;
            style.margin[0] = style.margin[0].min(1);
            style.margin[2] = 0;
            style.height = style.height.map(|h| h.min(1));
        }
        if hide || (style.positioned_outside_flow && style.invisible) {
            style.hidden = true;
        }
        style
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unmatched_rules_preserve_inheritance_and_html_hints() {
        let html = scraper::Html::parse_document(
            "<b style='--ink:blue;color:red'><span><img width=80><i style='color:var(--ink)'>x</i></span></b><div hidden></div>",
        );
        let node = |tag: &str| html.select(&Selector::parse(tag).unwrap()).next().unwrap();
        let mut sheet = Sheet::default();
        for _ in 0..2 {
            let parent = sheet.style(node("b"), &Style::default());
            let middle = sheet.style(node("span"), &parent);
            assert!(middle.bold);
            assert_eq!(middle.color.as_deref(), Some("red"));
            assert_eq!(
                sheet.style(node("i"), &middle).color.as_deref(),
                Some("blue")
            );
            assert_eq!(
                sheet.style(node("img"), &middle).width,
                Some(Length::Cells(10))
            );
            assert!(sheet.style(node("div"), &parent).hidden);
            sheet.add(".unrelated { display: none }");
        }
    }

    #[test]
    fn borders_expand_cascade_reset_and_keep_variable_components_pending() {
        let html = scraper::Html::parse_document("<div id='parent' style='border:3ch dotted red;color:blue'><p id='child' style='--frame:2px solid rgb(10, 20, 30);border:var(--frame);border-left-width:12ch;border-top:none;border-bottom-color:transparent'></p></div><p id='invalid' style='border:solid red;border-style:nonsense;border-left-width:-1px'></p>");
        let mut sheet = Sheet::default();
        sheet.add("#child { border-right-color:lime !important; }");
        let parent = sheet.style(
            html.select(&Selector::parse("#parent").unwrap())
                .next()
                .unwrap(),
            &Style::default(),
        );
        let child = sheet.style(
            html.select(&Selector::parse("#child").unwrap())
                .next()
                .unwrap(),
            &parent,
        );
        assert_eq!(child.borders[0].cells(), 0);
        assert_eq!(child.borders[1].style, BorderStyle::Solid);
        assert_eq!(child.borders[1].color.as_deref(), Some("lime"));
        assert_eq!(child.borders[2].color.as_deref(), Some("transparent"));
        assert_eq!(child.borders[3].cells(), 3);
        assert_eq!(
            crate::colors::rgb(child.borders[3].color.as_deref().unwrap()),
            Some((10, 20, 30))
        );
        let invalid = sheet.style(
            html.select(&Selector::parse("#invalid").unwrap())
                .next()
                .unwrap(),
            &parent,
        );
        assert!(invalid
            .borders
            .iter()
            .all(|side| side.style == BorderStyle::Solid && side.cells() == 1));
        let child_html = scraper::Html::parse_document(
            "<div style='border:solid blue;border:var(--missing)'></div>",
        );
        let style = sheet.style(
            child_html
                .select(&Selector::parse("div").unwrap())
                .next()
                .unwrap(),
            &parent,
        );
        assert!(
            style.borders.iter().all(|side| side.cells() == 0),
            "invalid computed shorthand cannot reveal older declarations"
        );
        let no_border = sheet.style(
            html.select(&Selector::parse("#invalid").unwrap())
                .next()
                .unwrap(),
            &Style::default(),
        );
        assert_eq!(no_border.borders[0].color.as_deref(), Some("red"));
    }
    use scraper::Html;
    #[test]
    fn custom_properties_inherit_computed_values_and_expand_shorthands_in_order() {
        let html=Html::parse_document("<div id=parent><p id=child style='--Tone:blue; padding:var(--Spacing);padding-left:5ch; margin-left:7ch;margin:var(--missing);color:var(--Alias);width:var(--n)px'>text</p></div>");
        let mut sheet = Sheet::default();
        sheet.add("#parent{--Tone:RED;--Alias:var(--Tone);--Spacing:1ch 2ch;--n:20} #child{--Tone:green!important} ");
        let parent = sheet.style(
            html.select(&Selector::parse("#parent").unwrap())
                .next()
                .unwrap(),
            &Style::default(),
        );
        let child = sheet.style(
            html.select(&Selector::parse("#child").unwrap())
                .next()
                .unwrap(),
            &parent,
        );
        assert_eq!(child.color.as_deref(), Some("red"));
        assert_eq!(child.padding, [1, 2, 1, 5]);
        assert_eq!(child.margin, [0; 4]);
        assert_eq!(
            child.width, None,
            "variable tokens cannot join a following unit"
        );
        assert_eq!(
            child.variables.get("--Tone").and_then(Option::as_deref),
            Some("green")
        );
    }
    #[test]
    fn variables_fallback_cycles_case_and_inline_policy_do_not_corrupt_styles() {
        let html=Html::parse_document("<p style='--Accent:blue;color:var(--accent,var(--Accent));background:var(--bad,var(--missing,rgb(1, 2, 3)));--bad:var(--bad);--kept:red;--kept:var(bad)'>Text</p>");
        let element = html.select(&Selector::parse("p").unwrap()).next().unwrap();
        let mut sheet = Sheet::default();
        sheet.add("p{--Accent:rebeccapurple;color:var(--Accent)}");
        let style = sheet.style(element, &Style::default());
        assert_eq!(style.color.as_deref(), Some("blue"));
        assert_eq!(
            crate::colors::rgb(style.background.as_deref().unwrap()),
            Some((1, 2, 3))
        );
        assert_eq!(
            style.variables.get("--kept").and_then(Option::as_deref),
            Some("red")
        );
        let blocked = sheet.style_allowed(element, &Style::default(), false);
        assert_eq!(blocked.color.as_deref(), Some("rebeccapurple"));
        assert!(blocked.background.is_none());
    }
    #[test]
    fn cascade_specificity_inheritance_and_important() {
        let html = Html::parse_document(
            "<div id='parent'><span class='code' style='color: blue'>x</span></div>",
        );
        let el = html
            .select(&Selector::parse("span").unwrap())
            .next()
            .unwrap();
        let mut sheet = Sheet::default();
        sheet.add("span { color: red; } #parent .code {color: green !important;} .code {font-weight: bold;}");
        let result = sheet.style(
            el,
            &Style {
                white_space: WhiteSpace::Preserve,
                ..Style::default()
            },
        );
        assert_eq!(result.color.as_deref(), Some("green"));
        assert!(result.bold);
        assert_eq!(result.white_space, WhiteSpace::Preserve);
    }
}

#[cfg(test)]
mod attribute_index_tests {
    use super::*;

    #[test]
    fn attributes_filter_candidates_without_skipping_siblings_or_negations() {
        let doc = scraper::Html::parse_document(
            r#"<main data-title="] with spaces"><p data-name="item" title="A">First</p><p title="B">Second</p></main>"#,
        );
        let mut sheet = Sheet::new(80);
        sheet.add(r#"[data-name^="it"][TITLE]{color:red} [data-title="] with spaces"] > [title="B"]{color:blue} :not([data-name]){font-weight:bold} [data-name] + p{background-color:green}"#);
        assert!(sheet.index.attributes.contains_key("title"));
        assert!(sheet.index.attributes.contains_key("data-name"));
        let sel = Selector::parse("p").unwrap();
        let mut nodes = doc.select(&sel);
        let first = sheet.style(nodes.next().unwrap(), &Style::default());
        let next = sheet.style(nodes.next().unwrap(), &Style::default());
        assert_eq!(first.color.as_deref(), Some("red"));
        assert_eq!(next.color.as_deref(), Some("blue"));
        assert!(next.bold && !first.bold);
        assert_eq!(next.background.as_deref(), Some("green"));
    }
}
