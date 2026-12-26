//! Deliberately bounded CSS subset; unsupported rules retain readable flow layout.
#[cfg(test)]
mod attribute_index_tests;
mod borders;
mod cascade;
mod declarations;
mod heuristics;
mod lengths;
mod properties;
mod shadow;
#[cfg(test)]
mod tests;
use borders::{
    border_color, border_component, border_shorthand, border_style, border_width, border_words,
};
use declarations::{declarations, valid_keyword, Value};
pub(crate) use heuristics::is_launcher;
use heuristics::{
    has_visible_twin, icon_font, is_decorative_copy, is_offscreen, is_row_in_card, script_spot,
};
use lengths::{
    box_length, flex_parts, length, named_tracks, pulled_rows, spacing, spacing_capped, tracks,
};
use scraper::{ElementRef, Selector};
use serde::{Deserialize, Serialize};
pub(crate) use shadow::Context as ShadowContext;
use std::collections::HashMap;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub hidden: bool,
    pub invisible: bool,
    /// `cursor: pointer`: the page says that this can be pressed.
    pub pointer: bool,
    /// It says so for this element and not for the one around it.
    pub pointer_starts: bool,
    pub block: Option<bool>,
    pub white_space: WhiteSpace,
    /// `white-space: nowrap`: the words ask to stand on one line.
    pub nowrap: bool,
    pub color: Option<String>,
    /// `fill` and `stroke` (inherited), as the stylesheets give them to parts of a drawing.
    pub paints: Option<std::rc::Rc<[Option<String>; 2]>>,
    pub background: Option<String>,
    /// The address of a background picture, and whether it is fitted to its box: one that is not
    /// is a pattern or a part of a sheet of icons.
    pub backdrop: Option<std::rc::Rc<str>>,
    pub backdrop_fits: bool,
    /// Hidden for repeating the link beside it, but with a background picture to show.
    pub preview: bool,
    pub bold: bool,
    /// `list-style: none` (inherited): list items draw no marker.
    pub no_marker: bool,
    /// `list-style-type` (inherited).
    pub list_style: ListStyle,
    /// `text-transform` (inherited).
    pub transform: Transform,
    /// `content`, used for `::before` and `::after` only.
    pub content: Option<String>,
    pub margin: [usize; 4],
    pub auto_margin_left: bool,
    pub auto_margin_right: bool,
    pub padding: [usize; 4],
    /// Rows a negative top and bottom margin takes back.
    pub pulled: [usize; 2],
    pub borders: [BorderSide; 4],
    pub border_box: bool,
    pub width: Option<Length>,
    pub min_width: Option<Length>,
    pub max_width: Option<Length>,
    pub height: Option<usize>,
    pub columns: Option<Vec<Track>>,
    /// Columns whose lines have names (`[content-start] minmax(0, 48rem) [content-end]`).
    pub named_columns: Option<Box<NamedColumns>>,
    /// The names in `grid-column`, of the line an item starts at and the one it ends at.
    pub grid_column_names: [Option<String>; 2],
    /// Tracks of `grid-template-rows`; `0` when the rows are implicit.
    pub grid_rows: usize,
    /// Rows this grid item spans; `0` is the default of one, `usize::MAX` is `1 / -1`.
    pub grid_row_span: usize,
    /// Explicit grid lines of `grid-row` (`0` when not given).
    pub grid_row_start: i32,
    pub grid_row_end: i32,
    /// `grid-auto-flow: dense` lets later items fill earlier holes.
    pub grid_dense: bool,
    /// `grid-auto-flow: column` fills a column before starting the next.
    pub grid_flow_column: bool,
    /// `grid-template-areas`: one list of area names per row (`.` marks an empty cell).
    pub grid_areas: Vec<Vec<String>>,
    /// `grid-area: name` of a grid item.
    pub grid_area: Option<String>,
    pub flex: bool,
    /// A flex container whose direction is a column; `flex` is then false.
    pub flex_column: bool,
    /// `display: contents`: no box of its own, the children take its place.
    pub contents: bool,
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
    /// Where the items of a grid stand across their cells; `None` fills them.
    pub justify_items: Option<Align>,
    pub justify_self: Option<Align>,
    /// `flex-direction: row-reverse`.
    pub reverse: bool,
    /// `flex-direction: column-reverse`: the children stack bottom to top.
    pub column_reverse: bool,
    pub order: i32,
    /// Columns this grid item spans; `0` is the default of one, `usize::MAX` is `1 / -1`.
    pub grid_span: usize,
    /// Explicit grid lines of `grid-column` (`0` when not given; negatives count from the end).
    pub grid_start: i32,
    pub grid_end: i32,
    pub positioned_outside_flow: bool,
    /// Shrunk to a pixel out of the flow: there for screen readers, not to be seen.
    pub tucked: bool,
    /// `float`: 0 none, 1 left, 2 right. Runs of floats are laid out as a row.
    pub float_side: u8,
    /// `inline-flex` or `inline-grid`: neighbours share a row while they fit.
    pub inline_box: bool,
    /// `inline-block`: laid out inside, but sitting in a line outside.
    pub inline_block: bool,
    /// `clear`: 1 left, 2 right, 3 both.
    pub clear: u8,
    /// `table-layout: fixed`: columns follow the first row, not what the cells hold.
    pub fixed_columns: bool,
    /// Newspaper columns the content flows into (`columns`, `column-count`).
    pub column_count: u8,
    /// `overflow` other than visible, or `flow-root`: the box is as tall as its floats.
    pub contains_floats: bool,
    /// What runs past its sides is not shown, and no scrolling brings it back.
    pub clips: bool,
    /// `text-align`: 0 start, 1 centre, 2 end.
    pub text_align: u8,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub z_index: i32,
    /// The size a picture or a player asks for, before terminal limits.
    pub picture: PictureSize,
    /// `position: fixed` pinned to the top edge (a `top` offset and no `bottom`).
    pub fixed: bool,
    /// As tall as the screen.
    pub screen_high: bool,
    pub has_top: bool,
    pub has_bottom: bool,
    pub has_left: bool,
    /// No wider, or no higher, than a line a page draws: an empty box of a few pixels.
    pub thin: [bool; 2],
    /// Where a script put a positioned box, in pixels from the corner of what holds it.
    pub spot: Option<(f32, f32)>,
    /// Boxes positioned inside this one are measured from its corner.
    pub holds_positioned: bool,
    pub has_right: bool,
    pub column_gap: usize,
    pub row_gap: usize,
    pub variables: std::sync::Arc<crate::css_variables::Computed>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Transform {
    #[default]
    None,
    Upper,
    Lower,
    Capitalize,
}
impl Transform {
    pub fn apply(self, text: &str) -> std::borrow::Cow<'_, str> {
        match self {
            Self::None => text.into(),
            Self::Upper => text.to_uppercase().into(),
            Self::Lower => text.to_lowercase().into(),
            Self::Capitalize => {
                let mut inside = false;
                let mut result = String::with_capacity(text.len());
                for c in text.chars() {
                    if inside || !c.is_alphanumeric() {
                        result.push(c);
                    } else {
                        result.extend(c.to_uppercase());
                    }
                    inside = c.is_alphanumeric() || inside && !c.is_whitespace();
                }
                result.into()
            }
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListStyle {
    #[default]
    Bullet,
    Decimal,
    Alpha(bool),
    Roman(bool),
}
impl ListStyle {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "disc" | "circle" | "square" | "initial" => Self::Bullet,
            "decimal" | "decimal-leading-zero" => Self::Decimal,
            "lower-alpha" | "lower-latin" => Self::Alpha(false),
            "upper-alpha" | "upper-latin" => Self::Alpha(true),
            "lower-roman" => Self::Roman(false),
            "upper-roman" => Self::Roman(true),
            _ => return None,
        })
    }
    fn from_attribute(kind: &str) -> Option<Self> {
        Some(match kind {
            "1" => Self::Decimal,
            "a" => Self::Alpha(false),
            "A" => Self::Alpha(true),
            "i" => Self::Roman(false),
            "I" => Self::Roman(true),
            _ => return Self::named(&kind.to_ascii_lowercase()),
        })
    }
    /// The marker of item `number`; numbers a system cannot write are decimal.
    pub fn marker(self, number: i32) -> String {
        let text = match self {
            Self::Bullet => return "•".into(),
            Self::Alpha(_) if number > 0 => {
                let (mut rest, mut letters) = (number, Vec::new());
                while rest > 0 {
                    rest -= 1;
                    letters.push(char::from(b'a' + (rest % 26) as u8));
                    rest /= 26;
                }
                letters.iter().rev().collect()
            }
            Self::Roman(_) if (1..4000).contains(&number) => {
                let (mut rest, mut text) = (number, String::new());
                for (value, digits) in [
                    (1000, "m"),
                    (900, "cm"),
                    (500, "d"),
                    (400, "cd"),
                    (100, "c"),
                    (90, "xc"),
                    (50, "l"),
                    (40, "xl"),
                    (10, "x"),
                    (9, "ix"),
                    (5, "v"),
                    (4, "iv"),
                    (1, "i"),
                ] {
                    while rest >= value {
                        text.push_str(digits);
                        rest -= value;
                    }
                }
                text
            }
            _ => number.to_string(),
        };
        match self {
            Self::Alpha(true) | Self::Roman(true) => text.to_uppercase() + ".",
            _ => text + ".",
        }
    }
}
/// Sizes in columns of ten pixels in both directions, so that they keep their proportions.
/// The outer `None` means that no rule names the property, the inner one `auto`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PictureSize {
    pub width: Option<Option<Length>>,
    pub height: Option<Option<Length>>,
    pub max_height: Option<Length>,
    /// Width divided by height.
    pub ratio: Option<f32>,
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
/// `justify-items` and `justify-self`: also `left` and `right`.
fn justified(value: &str) -> Option<Align> {
    match value {
        "left" => Some(Align::Start),
        "right" => Some(Align::End),
        _ => align(value),
    }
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
/// The name of a grid line, where the value is nothing else.
fn line_name(value: &str) -> Option<String> {
    let name = value.trim();
    (!name.is_empty()
        && !matches!(name, "auto" | "span")
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        && name.parse::<i32>().is_err())
    .then(|| name.to_owned())
}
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    Fixed(Length),
    Fraction(usize),
    /// `minmax(0, <share>fr)`: a share that does not grow for what stands in it.
    Share(usize),
    /// `min-content`: as wide as the widest item that states a width, and an equal share when
    /// none does.
    Content,
    /// `max-content`, `fit-content()`, or `auto` beside an `fr` track: as wide as its widest item.
    Fit,
    /// `repeat(auto-fit | auto-fill, minmax(<min>, 1fr))`: as many equal tracks as fit.
    Auto(Length),
}
/// A list of columns and where its named lines are, counted from one.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedColumns {
    pub tracks: Vec<Track>,
    pub lines: Vec<(String, i32)>,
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
#[cfg(test)]
pub fn flex_grow_for_test(value: &str) -> Option<f32> {
    flex_parts(value)?[0].parse().ok()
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
    if !text.contains(':') {
        return text;
    }
    // Negated first: the parser does not take a negation inside a negation.
    for (state, attribute) in [
        (":not(:enabled)", "[disabled]"),
        (":not(:optional)", "[required]"),
    ] {
        text = text.replace(state, attribute);
    }
    for (state, attribute) in [
        ("checked", "[checked]"),
        ("disabled", "[disabled]"),
        ("enabled", ":not([disabled])"),
        ("required", "[required]"),
        ("optional", ":not([required])"),
        ("any-link", "[href]"),
        ("link", "[href]"),
        ("popover-open", "[data-metis-popover]"),
        ("modal", "[open]"),
    ] {
        text = state_as_attribute(&text, state, attribute);
    }
    text
}
/// The snapshot of a page carries these states as attributes, which selectors can match.
fn state_as_attribute(text: &str, state: &str, attribute: &str) -> String {
    let mut out = String::new();
    let mut quote = None;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let before = out.chars().next_back();
        if quote == Some(c) && before != Some('\\') {
            quote = None;
        } else if quote.is_none() && matches!(c, '"' | '\'') {
            quote = Some(c);
        } else if quote.is_none() && c == ':' && !matches!(before, Some('\\' | ':')) {
            if let Some(after) = rest[1..].strip_prefix(state).filter(|after| {
                !after.starts_with(|c: char| c.is_alphanumeric() || "-_\\(".contains(c))
            }) {
                out.push_str(attribute);
                rest = after;
                continue;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}
/// The character an escape stands for, and how much of the text after its `\` it takes.
fn unescape(after: &str) -> Option<(char, usize)> {
    let hex = after
        .bytes()
        .take(6)
        .take_while(u8::is_ascii_hexdigit)
        .count();
    if hex == 0 {
        let c = after.chars().next()?;
        return (!matches!(c, '\n' | '\r' | '\x0c')).then_some((c, c.len_utf8()));
    }
    let code = u32::from_str_radix(&after[..hex], 16).ok()?;
    let c = char::from_u32(code)
        .filter(|&c| c != '\0')
        .unwrap_or('\u{fffd}');
    // One space after a hexadecimal escape ends it and is not part of the name.
    let space = after[hex..].starts_with([' ', '\t', '\n', '\r', '\x0c']);
    Some((c, hex + usize::from(space)))
}

/// The identifier at the start of `text`, with its escapes read.
fn identifier(mut text: &str) -> String {
    let mut name = String::new();
    while let Some(c) = text.chars().next() {
        if c == '\\' {
            let Some((c, taken)) = unescape(&text[1..]) else {
                break;
            };
            name.push(c);
            text = &text[1 + taken..];
        } else if c.is_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii() {
            name.push(c);
            text = &text[c.len_utf8()..];
        } else {
            break;
        }
    }
    name
}

/// The characters of a selector that are its structure: neither escaped nor inside quotes.
fn bare(selector: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut quote = None;
    let mut skip = 0;
    selector.char_indices().filter(move |&(index, c)| {
        if index < skip {
            return false;
        }
        if c == '\\' {
            let taken = unescape(&selector[index + 1..]).map_or(0, |(_, taken)| taken);
            skip = index + 1 + taken;
            return false;
        }
        if let Some(delimiter) = quote {
            if c == delimiter {
                quote = None;
            }
            return false;
        }
        if matches!(c, '\'' | '"') {
            quote = Some(c);
            return false;
        }
        true
    })
}

pub(crate) fn rule_key(selector: &str) -> Option<(char, String)> {
    let mut start = 0;
    let (mut round, mut square) = (0usize, 0usize);
    for (index, c) in bare(selector) {
        match c {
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
    if bare(compound).any(|(_, c)| c == '|') {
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
    if compound.starts_with(char::is_alphabetic) {
        tag = Some(identifier(compound));
    }
    for (index, c) in bare(compound) {
        match c {
            '(' => round += 1,
            ')' => round = round.saturating_sub(1),
            '[' => square += 1,
            ']' => square = square.saturating_sub(1),
            '#' if round == 0 && square == 0 && id.is_none() => {
                id = Some(identifier(&compound[index + 1..]))
            }
            '.' if round == 0 && square == 0 && class.is_none() => {
                class = Some(identifier(&compound[index + 1..]))
            }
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
/// `a::before` as `a`, and whether it is the one after the element.
fn generated_selector(selector: &str) -> Option<(String, bool)> {
    let (owner, name) = selector.rsplit_once(':')?;
    let after = match name.to_ascii_lowercase().as_str() {
        "before" => false,
        "after" => true,
        _ => return None,
    };
    let owner = owner.strip_suffix(':').unwrap_or(owner);
    Some(match owner.chars().next_back() {
        Some(c) if !c.is_whitespace() && !matches!(c, '>' | '+' | '~') => (owner.into(), after),
        _ => (format!("{owner}*"), after),
    })
}
/// The text of a `content` value. Counters are not kept, so a value with one has none.
pub(crate) fn content_text(value: &str, element: ElementRef<'_>) -> Option<String> {
    let mut parser = cssparser::Parser::new(value);
    let mut text = String::new();
    while let Ok(token) = parser.next().cloned() {
        use cssparser::Token;
        match token {
            Token::QuotedString(part) => text.push_str(&part),
            Token::Function(name) if name.eq_ignore_ascii_case("attr") => {
                let name = parser
                    .parse_nested_block(|block| {
                        let name = block.expect_ident_cloned()?;
                        while block.next().is_ok() {}
                        Ok::<_, cssparser::ParseError<()>>(name)
                    })
                    .ok()?;
                text.push_str(
                    element
                        .value()
                        .attr(&name.to_ascii_lowercase())
                        .unwrap_or(""),
                );
            }
            Token::Ident(name) if name.eq_ignore_ascii_case("open-quote") => text.push('“'),
            Token::Ident(name) if name.eq_ignore_ascii_case("close-quote") => text.push('”'),
            // What follows is for screen readers.
            Token::Delim('/') => break,
            _ => return None,
        }
    }
    Some(text)
}
#[derive(Clone)]
pub struct Sheet {
    rules: Vec<Rule>,
    index: RuleIndex,
    /// Rules for `::before` and `::after`, with the pseudo-element taken off their selectors.
    generated: [Option<Box<Sheet>>; 2],
    viewport: crate::Viewport,
    /// Custom-property tables already computed for this document.
    variables: crate::css_variables::Memo,
}
impl Default for Sheet {
    fn default() -> Self {
        Self::new(80)
    }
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
    pub(crate) fn may_have_fixed(&self) -> bool {
        self.rules.iter().any(|rule| {
            rule.declarations.iter().any(|(name, value, _)| {
                name == "position"
                    && (value.raw().eq_ignore_ascii_case("fixed") || value.raw().contains('('))
            })
        })
    }

    pub fn new(viewport: impl Into<crate::Viewport>) -> Self {
        Self {
            rules: Vec::new(),
            index: RuleIndex::default(),
            generated: [None, None],
            viewport: viewport.into(),
            variables: Default::default(),
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
    pub(crate) fn large(&self) -> bool {
        self.rules.len() >= 64
    }
    pub fn matches_media(&self, text: Option<&str>) -> bool {
        text.is_none_or(|text| crate::css_rules::media(text, self.viewport))
    }
    pub fn add(&mut self, text: &str) {
        self.add_nested(text, 0, false, MAX_RULES);
    }
    /// Share one rule budget across the component stylesheets on a page.
    pub(crate) fn add_bounded(&mut self, text: &str, remaining: &mut usize) {
        let before = self.size();
        self.add_nested(text, 0, false, before + *remaining);
        *remaining -= self.size() - before;
    }
    pub(crate) fn size(&self) -> usize {
        let generated = self.generated.iter().flatten();
        self.rules.len() + generated.map(|sheet| sheet.rules.len()).sum::<usize>()
    }
    fn insert(
        &mut self,
        text: &str,
        selector: Selector,
        rule: &crate::css_rules::Rule,
        layered: bool,
    ) {
        let at = self.rules.len();
        match rule_key(text) {
            Some(('[', name)) => self.index.attributes.entry(name).or_default().push(at),
            Some(('#', name)) => self.index.ids.entry(name).or_default().push(at),
            Some(('.', name)) => self.index.classes.entry(name).or_default().push(at),
            Some((_, name)) => self.index.tags.entry(name).or_default().push(at),
            None => self.index.other.push(at),
        }
        self.rules.push(Rule {
            layered,
            selector,
            specificity: specificity(text),
            declarations: declarations(&rule.body),
        });
    }
    fn add_nested(&mut self, text: &str, depth: usize, layered: bool, limit: usize) {
        if text.len() > MAX_SHEET_BYTES || depth >= 16 || self.size() >= limit {
            return;
        }
        for rule in crate::css_rules::rules(text) {
            self.add_rule(rule, &[], depth, layered, limit);
        }
    }

    /// One rule, standing alone or written inside the style rule `parents` select.
    fn add_rule(
        &mut self,
        rule: crate::css_rules::Rule,
        parents: &[String],
        depth: usize,
        layered: bool,
        limit: usize,
    ) {
        if depth >= 16 || self.size() >= limit {
            return;
        }
        if rule.media {
            if !self.matches_media(Some(&rule.prelude)) {
                return;
            }
            let layered = layered || rule.layer;
            if parents.is_empty() {
                self.add_nested(&rule.body, depth + 1, layered, limit);
            } else {
                // What a grouping rule inside a style rule declares is that rule's.
                self.add_style(parents, &rule, depth, layered, limit);
            }
            return;
        }
        let mut selectors = crate::css_rules::selectors(&rule.prelude);
        if !parents.is_empty() {
            selectors = crate::css_rules::resolve(parents, &selectors);
        }
        self.add_style(&selectors, &rule, depth, layered, limit);
    }

    fn add_style(
        &mut self,
        selectors: &[String],
        rule: &crate::css_rules::Rule,
        depth: usize,
        layered: bool,
        limit: usize,
    ) {
        let inner = crate::css_rules::nested(&rule.body);
        // A rule that only holds other rules declares nothing of its own.
        if inner.is_empty() || !crate::css_rules::declarations(&rule.body).is_empty() {
            for selector in selectors {
                if self.size() >= limit {
                    return;
                }
                self.add_selector(selector, rule, layered);
            }
        }
        for child in inner {
            self.add_rule(child, selectors, depth + 1, layered, limit);
        }
    }

    fn add_selector(&mut self, selector: &str, rule: &crate::css_rules::Rule, layered: bool) {
        let selector = static_selector(selector);
        if let Some((owner, after)) = generated_selector(selector.trim()) {
            if let Ok(parsed) = Selector::parse(&owner) {
                let viewport = self.viewport;
                self.generated[usize::from(after)]
                    .get_or_insert_with(|| Box::new(Self::new(viewport)))
                    .insert(&owner, parsed, rule, layered);
            }
            return;
        }
        if let Some((parsed, boundary)) = shadow::Boundary::parse(selector.trim()) {
            self.index.boundary.push((self.rules.len(), boundary));
            self.rules.push(Rule {
                layered,
                selector: parsed,
                specificity: specificity(&selector),
                declarations: declarations(&rule.body),
            });
        } else if let Ok(parsed) = Selector::parse(selector.trim()) {
            self.insert(selector.trim(), parsed, rule, layered);
        }
    }
}
