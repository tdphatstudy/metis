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
        for (name, (_, value)) in values {
            match name.as_str() {
                "display" => match value.as_str() {
                    "none" => style.hidden = true,
                    "block" => style.block = Some(true),
                    "inline" => style.block = Some(false),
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
                "background-color" => style.background = Some(value),
                _ => {}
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
