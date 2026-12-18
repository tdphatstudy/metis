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
use heuristics::{has_visible_twin, icon_font, is_decorative_copy, is_offscreen, is_row_in_card};
use lengths::{box_length, flex_parts, length, spacing, spacing_capped, tracks};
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
    /// `flex-direction: column-reverse`: the children stack bottom to top.
    pub column_reverse: bool,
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    Fixed(Length),
    Fraction(usize),
    /// `min-content` or `max-content`: as wide as the widest item that states a width, and an
    /// equal share when none does.
    Content,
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
    text
}
pub(crate) fn rule_key(selector: &str) -> Option<(char, String)> {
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
    viewport: crate::Viewport,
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
            viewport: viewport.into(),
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
}
