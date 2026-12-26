use super::*;

/// Apply the winning declarations of one element to its style. `ordered` is sorted by property
/// name: HashMap order differs per process and some declarations interact.
pub(super) fn apply_declarations(
    style: &mut Style,
    ordered: Vec<(String, String)>,
    parent: &Style,
    until_found: bool,
) {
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
                    "contents" => style.contents = true,
                    "block" | "block flow" | "flow-root" | "block flow-root" | "list-item" => {
                        style.block = Some(true);
                        style.contains_floats |= display.contains("flow-root");
                    }
                    "inline" | "inline flow" | "inline-block" | "inline flow-root" | "initial"
                    | "unset" => {
                        style.block = Some(false);
                        style.inline_block = display == "inline-block";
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
            // After any pictures comes the keyword to fall back to.
            "cursor" => {
                style.pointer = match value.rsplit(',').next().unwrap_or("").trim() {
                    "inherit" | "unset" => parent.pointer,
                    keyword => keyword == "pointer",
                };
                style.pointer_starts = style.pointer && !parent.pointer;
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
            "list-style-type" => {
                let words = value.split_ascii_whitespace().collect::<Vec<_>>();
                if words.contains(&"none") {
                    style.no_marker = true;
                } else if !matches!(value.as_str(), "inherit" | "unset") {
                    style.no_marker = false;
                    if let Some(kind) = words.iter().find_map(|word| ListStyle::named(word)) {
                        style.list_style = kind;
                    }
                }
            }
            "text-wrap" => style.nowrap = value == "nowrap",
            "white-space" => {
                style.nowrap = match value.as_str() {
                    "nowrap" => true,
                    "normal" | "initial" | "pre" | "pre-wrap" | "pre-line" | "break-spaces" => {
                        false
                    }
                    _ => parent.nowrap,
                };
                style.white_space = match value.as_str() {
                    "pre" => WhiteSpace::Preserve,
                    "pre-wrap" | "break-spaces" => WhiteSpace::PreserveWrap,
                    "pre-line" => WhiteSpace::PreserveLines,
                    "normal" | "nowrap" | "initial" => WhiteSpace::Normal,
                    _ => parent.white_space,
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
            "bottom" => style.has_bottom = !matches!(value.as_str(), "auto" | "unset" | "initial"),
            "left" => style.has_left = !matches!(value.as_str(), "auto" | "unset" | "initial"),
            "right" => style.has_right = !matches!(value.as_str(), "auto" | "unset" | "initial"),
            "position" => {
                style.fixed = value == "fixed";
                style.positioned_outside_flow = matches!(value.as_str(), "absolute" | "fixed")
                    || value == "inherit" && parent.positioned_outside_flow;
            }
            "width" => {
                style.width = box_length(&value);
                style.picture.width = Some(style.width);
            }
            "min-width" => style.min_width = box_length(&value),
            "max-width" => style.max_width = box_length(&value),
            "height" => {
                style.screen_high = value == "100%" || value.contains("vh");
                style.height = spacing_capped(&value, true, 8);
                style.picture.height = Some(box_length(&value));
            }
            "max-height" => style.picture.max_height = box_length(&value),
            "aspect-ratio" => {
                let (wide, high) = value.split_once('/').unwrap_or((&value, "1"));
                let number = |text: &str| {
                    let text = text.trim().trim_start_matches("auto").trim();
                    text.parse::<f32>()
                        .ok()
                        .filter(|n| (0.001..=1e6).contains(n))
                };
                style.picture.ratio = number(wide).zip(number(high)).map(|(w, h)| w / h);
            }
            "text-align" => {
                style.text_align = match value.as_str() {
                    "center" | "-webkit-center" | "-moz-center" => 1,
                    "right" | "end" | "-webkit-right" => 2,
                    "inherit" | "unset" => parent.text_align,
                    _ => 0,
                }
            }
            "text-transform" => {
                style.transform = match value.as_str() {
                    "uppercase" => Transform::Upper,
                    "lowercase" => Transform::Lower,
                    "capitalize" => Transform::Capitalize,
                    "inherit" | "unset" => parent.transform,
                    _ => Transform::None,
                }
            }
            "content" => style.content = Some(value),
            "font-style" => {
                style.italic = match value.split_whitespace().next() {
                    Some("italic" | "oblique") => true,
                    Some("normal" | "initial") => false,
                    _ => parent.italic,
                }
            }
            "text-decoration-line" => {
                // Decorations go through to descendants: `none` only drops the element's own.
                let has = |word| value.split_whitespace().any(|part| part == word);
                style.underline = parent.underline || has("underline");
                style.strike = parent.strike || has("line-through");
            }
            "table-layout" => style.fixed_columns = value == "fixed",
            "clear" => {
                style.clear = match value.as_str() {
                    "left" | "inline-start" => 1,
                    "right" | "inline-end" => 2,
                    "both" => 3,
                    _ => 0,
                }
            }
            "overflow" | "overflow-x" | "overflow-y" => {
                style.contains_floats |= value
                    .split_whitespace()
                    .any(|word| matches!(word, "hidden" | "clip" | "auto" | "scroll"));
                // The shorthand comes first in name order, so `overflow-x` has the last word.
                if name != "overflow-y" {
                    style.clips = value
                        .split_whitespace()
                        .next()
                        .is_some_and(|word| matches!(word, "hidden" | "clip"));
                }
            }
            "z-index" => style.z_index = value.trim().parse().unwrap_or(0),
            // The count among the words of `columns`; a lone width keeps one column.
            "columns" | "column-count" => {
                style.column_count = value
                    .split_whitespace()
                    .find_map(|word| word.parse::<u8>().ok())
                    .map_or(0, |count| count.min(6));
            }
            "grid-template-columns" => {
                // An unsupported value keeps the one-column default instead
                // of erasing it, so later grid layout stays deterministic.
                if let Some(parsed) = tracks(&value) {
                    style.columns = Some(parsed);
                }
                style.named_columns = named_tracks(&value).map(Box::new);
            }
            "grid-template-rows" => {
                if let Some(parsed) = tracks(&value) {
                    style.grid_rows = parsed.len();
                }
            }
            "grid-auto-flow" => {
                style.grid_flow_column = value.split_whitespace().any(|part| part == "column");
                style.grid_dense = value.split_whitespace().any(|part| part == "dense");
            }
            "grid-row" => {
                if let Some(n) = grid_span(&value) {
                    style.grid_row_span = n;
                }
                let (start, end) = value.split_once('/').unwrap_or((&value, ""));
                style.grid_row_start = grid_line(start);
                style.grid_row_end = grid_line(end);
            }
            "grid-row-start" | "grid-row-end" => {
                if let Some(n) = grid_span(&value) {
                    style.grid_row_span = n;
                }
                if name == "grid-row-start" {
                    style.grid_row_start = grid_line(&value);
                } else {
                    style.grid_row_end = grid_line(&value);
                }
            }
            "grid-template-areas" => style.grid_areas = area_rows(&value),
            "grid-template" => {
                // `rows / columns`, where a row may carry an area string.
                let (rows, columns) = value.split_once('/').unwrap_or((&value, ""));
                let areas = area_rows(rows);
                let has_areas = !areas.is_empty();
                if has_areas {
                    style.grid_areas = areas;
                }
                if let Some(parsed) = tracks(columns) {
                    style.columns = Some(parsed);
                }
                style.named_columns = named_tracks(columns).map(Box::new);
                if !has_areas {
                    if let Some(parsed) = tracks(rows) {
                        style.grid_rows = parsed.len();
                    }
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
            "justify-items" => style.justify_items = justified(&value),
            "justify-self" => style.justify_self = justified(&value),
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
                // One name alone is both: the area between `name-start` and `name-end`.
                let start = line_name(start);
                let end = if value.contains('/') {
                    line_name(end)
                } else {
                    start.clone()
                };
                style.grid_column_names = [start, end];
            }
            "grid-column-start" | "grid-column-end" => {
                if let Some(n) = grid_span(&value) {
                    style.grid_span = n;
                }
                if name == "grid-column-start" {
                    style.grid_start = grid_line(&value);
                    style.grid_column_names[0] = line_name(&value);
                } else {
                    style.grid_end = grid_line(&value);
                    style.grid_column_names[1] = line_name(&value);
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
                let values = border_words(&value);
                if let Some(first) = values.first() {
                    style.row_gap = spacing(first, true).unwrap_or(0);
                    style.column_gap = spacing(values.get(1).unwrap_or(first), false).unwrap_or(0);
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
                        if side % 2 == 0 {
                            style.pulled[side / 2] = 0;
                        }
                    } else {
                        style.padding[side] = n;
                    }
                } else if name.starts_with("margin-") && side % 2 == 0 {
                    if let Some(rows) = pulled_rows(&value) {
                        style.margin[side] = 0;
                        style.pulled[side / 2] = rows;
                    }
                }
            }
            "background-image" => {
                style.backdrop = (!value.is_empty()).then(|| value.as_str().into());
            }
            "background-size" => {
                style.backdrop_fits =
                    matches!(value.as_str(), "cover" | "contain" | "100%" | "100% 100%");
            }
            "fill" | "stroke" => {
                let paint = match value.as_str() {
                    "none" | "transparent" => Some("none".to_owned()),
                    "currentcolor" => Some("currentColor".to_owned()),
                    other => {
                        crate::colors::rgb(other).map(|(r, g, b)| format!("#{r:02x}{g:02x}{b:02x}"))
                    }
                };
                if paint.is_some() {
                    let paints = style.paints.get_or_insert_default();
                    std::rc::Rc::make_mut(paints)[usize::from(name == "stroke")] = paint;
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
}
