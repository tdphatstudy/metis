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
    declarations: Vec<(String, String, bool)>,
}
#[derive(Default, Clone)]
pub struct Sheet {
    rules: Vec<Rule>,
}
fn declarations(text: &str) -> Vec<(String, String, bool)> {
    let mut result = Vec::new();
    for part in text.split(';') {
        let Some((name, value)) = part.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        let important = value.ends_with("!important");
        let value = value
            .trim_end_matches("!important")
            .trim()
            .to_ascii_lowercase();
        if name == "background" {
            let color = if crate::colors::rgb(&value).is_some() {
                Some(value.as_str())
            } else {
                value
                    .split_whitespace()
                    .find(|s| crate::colors::rgb(s).is_some())
            };
            if let Some(color) = color {
                result.push(("background-color".into(), color.into(), important));
            }
            continue;
        }
        if name == "gap" {
            let values: Vec<_> = value.split_whitespace().collect();
            if let Some(first) = values.first() {
                result.push(("row-gap".into(), (*first).into(), important));
                result.push((
                    "column-gap".into(),
                    (*values.get(1).unwrap_or(first)).into(),
                    important,
                ));
            }
            continue;
        }
        if matches!(name.as_str(), "margin" | "padding") {
            let values: Vec<_> = value.split_whitespace().collect();
            let four = match values.as_slice() {
                [a] => Some([*a, *a, *a, *a]),
                [a, b] => Some([*a, *b, *a, *b]),
                [a, b, c] => Some([*a, *b, *c, *b]),
                [a, b, c, d] => Some([*a, *b, *c, *d]),
                _ => None,
            };
            if let Some(values) = four {
                for (side, value) in ["top", "right", "bottom", "left"].into_iter().zip(values) {
                    result.push((format!("{name}-{side}"), value.into(), important));
                }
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
            result.push((name, value, important));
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
    pub fn add(&mut self, text: &str) {
        if text.len() > 200_000 {
            return;
        }
        // Remove comments before processing the supported flat qualified rules.
        let mut cleaned = String::new();
        let mut rest = text;
        while let Some((prefix, tail)) = rest.split_once("/*") {
            cleaned.push_str(prefix);
            match tail.split_once("*/") {
                Some((_, after)) => rest = after,
                None => {
                    rest = "";
                    break;
                }
            }
        }
        cleaned.push_str(rest);
        for part in cleaned.split('}') {
            let Some((selectors, body)) = part.split_once('{') else {
                continue;
            };
            if selectors.contains('@') || body.contains('{') {
                continue;
            }
            for selector in selectors.split(',') {
                if self.rules.len() >= 2048 {
                    return;
                }
                if let Ok(parsed) = Selector::parse(selector.trim()) {
                    self.rules.push(Rule {
                        selector: parsed,
                        specificity: specificity(selector),
                        declarations: declarations(body),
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
        let mut values = HashMap::<String, ((bool, u32, usize), String)>::new();
        let mut apply =
            |declarations: &[(String, String, bool)], specificity: u32, order: usize| {
                for (name, value, important) in declarations {
                    let rank = (*important, specificity, order);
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
        let column = values
            .get("flex-direction")
            .is_some_and(|(_, v)| v.starts_with("column"));
        for (name, (_, value)) in values {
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
                "color" => style.color = Some(value),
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
