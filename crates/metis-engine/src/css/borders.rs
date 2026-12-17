use super::*;

pub(super) fn border_style(value: &str) -> Option<BorderStyle> {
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
pub(super) fn border_width(value: &str, vertical: bool) -> Option<usize> {
    match value {
        "thin" | "medium" | "thick" => Some(1),
        _ => match length(value, vertical)? {
            Length::Cells(n) => Some(n.min(3)),
            _ => None,
        },
    }
}
pub(super) fn border_color(value: &str) -> bool {
    matches!(value, "currentcolor" | "transparent") || crate::colors::rgb(value).is_some()
}
pub(super) fn border_component(component: &str, value: &str) -> bool {
    match component {
        "width" => border_width(value, false).is_some(),
        "style" => border_style(value).is_some(),
        "color" => border_color(value),
        _ => false,
    }
}
pub(super) fn border_words(value: &str) -> Vec<&str> {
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
pub(super) fn border_shorthand(value: &str) -> Option<[String; 3]> {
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
