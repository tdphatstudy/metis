//! Deliberately bounded CSS subset; unsupported rules retain readable flow layout.
use scraper::{ElementRef, Selector};
use std::collections::HashMap;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub hidden: bool,
    pub block: Option<bool>,
    pub preserve: bool,
    pub color: Option<String>,
    pub background: Option<String>,
    pub bold: bool,
    pub margin: [usize; 4],
    pub padding: [usize; 4],
    pub width: Option<Length>,
    pub min_width: Option<Length>,
    pub max_width: Option<Length>,
    pub height: Option<usize>,
    pub columns: Option<Vec<Track>>,
    pub flex: bool,
    pub grid: bool,
    pub column_gap: usize,
    pub row_gap: usize,
    pub variables: std::sync::Arc<std::collections::BTreeMap<String, Option<String>>>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    Fixed(Length),
    Fraction(usize),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Cells(usize),
    Percent(usize),
}
impl Length {
    pub fn resolve(self, available: usize) -> usize {
        match self {
            Self::Cells(n) => n,
            Self::Percent(p) => available.saturating_mul(p) / 100,
        }
    }
}
fn length(value: &str, vertical: bool) -> Option<Length> {
    let value = value.trim();
    if value == "0" {
        return Some(Length::Cells(0));
    }
    if let Some(p) = value.strip_suffix('%') {
        return p
            .parse::<usize>()
            .ok()
            .map(|n| Length::Percent(n.min(1000)));
    }
    for (suffix, scale) in [
        ("px", if vertical { 16.0 } else { 8.0 }),
        ("rem", 1.0),
        ("em", 1.0),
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
fn spacing(value: &str, vertical: bool) -> Option<usize> {
    match length(value, vertical)? {
        Length::Cells(n) => Some(n.min(if vertical { 8 } else { 120 })),
        _ => None,
    }
}
fn tracks(value: &str) -> Option<Vec<Track>> {
    let value = value.trim();
    if let Some(arguments) = value
        .strip_prefix("repeat(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let (count, track) = arguments.split_once(',')?;
        let count = count.trim().parse::<usize>().ok()?.clamp(1, 16);
        let parsed = tracks(track)?;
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
            Track::Fixed(length(part, false)?)
        });
    }
    (!result.is_empty()).then_some(result)
}
#[derive(Clone)]
struct Rule {
    selector: Selector,
    specificity: u32,
    declarations: Vec<(String, Value, bool)>,
}
#[derive(Clone)]
pub struct Sheet {
    rules: Vec<Rule>,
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
    Background(String),
}
impl Value {
    fn raw(&self) -> &str {
        match self {
            Self::Direct(v) | Self::Side(v, _) | Self::Gap(v, _) | Self::Background(v) => v,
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
            Self::Background(_) => {
                if crate::colors::rgb(&value).is_some() {
                    Some(value)
                } else {
                    value
                        .split_whitespace()
                        .find(|s| crate::colors::rgb(s).is_some())
                        .map(str::to_owned)
                }
            }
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
        if name == "background" {
            result.push((
                "background-color".into(),
                Value::Background(value),
                important,
            ));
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
            "display"
                | "visibility"
                | "white-space"
                | "color"
                | "background-color"
                | "background"
                | "grid-template-columns"
                | "flex-direction"
                | "gap"
                | "column-gap"
                | "row-gap"
                | "font-weight"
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
fn specificity(selector: &str) -> u32 {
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
            columns: columns.clamp(10, 240),
        }
    }
    pub fn matches_media(&self, text: Option<&str>) -> bool {
        text.is_none_or(|text| crate::css_rules::media(text, self.columns))
    }
    pub fn add(&mut self, text: &str) {
        self.add_nested(text, 0);
    }
    fn add_nested(&mut self, text: &str, depth: usize) {
        if text.len() > 200_000 || depth >= 16 {
            return;
        }
        for rule in crate::css_rules::rules(text) {
            if rule.media {
                if self.matches_media(Some(&rule.prelude)) {
                    self.add_nested(&rule.body, depth + 1);
                }
                continue;
            }
            for selector in crate::css_rules::selectors(&rule.prelude) {
                if self.rules.len() >= 2048 {
                    return;
                }
                if let Ok(parsed) = Selector::parse(selector.trim()) {
                    self.rules.push(Rule {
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
    pub fn style_allowed(
        &self,
        element: ElementRef<'_>,
        parent: &Style,
        inline_allowed: bool,
    ) -> Style {
        let mut style = Style {
            color: parent.color.clone(),
            bold: parent.bold
                || matches!(
                    element.value().name(),
                    "b" | "strong" | "th" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                ),
            preserve: parent.preserve || element.value().name() == "pre",
            background: parent.background.clone(),
            ..Style::default()
        };
        let mut values = HashMap::<String, ((bool, u32, usize, usize), Value)>::new();
        let mut apply = |declarations: &[(String, Value, bool)], specificity: u32, order: usize| {
            for (index, (name, value, important)) in declarations.iter().enumerate() {
                let rank = (*important, specificity, order, index);
                if values.get(name).is_none_or(|(old, _)| rank >= *old) {
                    values.insert(name.clone(), (rank, value.clone()));
                }
            }
        };
        for (order, rule) in self.rules.iter().enumerate() {
            if rule.selector.matches(&element) {
                apply(&rule.declarations, rule.specificity, order);
            }
        }
        if let Some(inline) = element.value().attr("style").filter(|_| inline_allowed) {
            apply(&declarations(inline), 1 << 24, self.rules.len());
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
        let column = values
            .get("flex-direction")
            .is_some_and(|v| v.starts_with("column"));
        for (name, value) in values {
            match name.as_str() {
                "display" => match value.as_str() {
                    "none" => style.hidden = true,
                    "block" => style.block = Some(true),
                    "inline" => style.block = Some(false),
                    "flex" | "inline-flex" => {
                        style.flex = true;
                        style.block = Some(true);
                    }
                    "grid" | "inline-grid" => {
                        style.grid = true;
                        style.columns.get_or_insert(vec![Track::Fraction(1)]);
                        style.block = Some(true);
                    }
                    _ => {}
                },
                "visibility" if value == "hidden" => style.hidden = true,
                "white-space" => {
                    style.preserve = matches!(value.as_str(), "pre" | "pre-wrap" | "break-spaces")
                }
                "font-weight" => {
                    style.bold = matches!(
                        value.as_str(),
                        "bold" | "bolder" | "600" | "700" | "800" | "900"
                    )
                }
                "width" => style.width = length(&value, false),
                "min-width" => style.min_width = length(&value, false),
                "max-width" => style.max_width = length(&value, false),
                "height" => style.height = spacing(&value, true),
                "grid-template-columns" => style.columns = tracks(&value),
                "flex-direction" if value.starts_with("column") => style.flex = false,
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
                name if name.starts_with("margin-") || name.starts_with("padding-") => {
                    let side = match name.rsplit('-').next() {
                        Some("top") => 0,
                        Some("right") => 1,
                        Some("bottom") => 2,
                        _ => 3,
                    };
                    if let Some(n) = spacing(&value, side % 2 == 0) {
                        if name.starts_with("margin-") {
                            style.margin[side] = n;
                        } else {
                            style.padding[side] = n;
                        }
                    }
                }
                "color" if crate::colors::rgb(&value).is_some() => style.color = Some(value),
                "background-color" if crate::colors::rgb(&value).is_some() => {
                    style.background = Some(value)
                }
                "background" => {
                    if crate::colors::rgb(&value).is_some() {
                        style.background = Some(value);
                    } else if let Some(color) = value
                        .split_whitespace()
                        .find(|s| crate::colors::rgb(s).is_some())
                    {
                        style.background = Some(color.into());
                    }
                }
                _ => {}
            }
        }
        if column {
            style.flex = false;
        }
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
        style
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use scraper::Html;
    #[test]
    fn custom_properties_inherit_computed_values_and_expand_shorthands_in_order() {
        let html=Html::parse_document("<div id=parent><p id=child style='--Tone:blue; padding:var(--Spacing);padding-left:5ch; margin-left:7ch;margin:var(--missing);color:var(--Alias);width:var(--n)px'></p></div>");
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
                preserve: true,
                ..Style::default()
            },
        );
        assert_eq!(result.color.as_deref(), Some("green"));
        assert!(result.bold);
        assert!(result.preserve);
    }
}
