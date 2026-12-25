use super::*;

#[derive(Clone)]
pub(super) enum Value {
    Direct(String),
    /// Text of `content`, which keeps its capitals.
    Text(String),
    Side(String, usize),
    BlockSpacing(Box<Value>),
    Gap(String, usize),
    Flex(String, usize),
    Background(String),
    /// The first picture of a background; `true` for one in a `style` attribute, whose address
    /// is relative to the page. Those of a sheet are relative to a file that is not known here.
    Backdrop(String, bool),
    Border(String, usize),
    BorderSides(String, usize, &'static str),
}
impl Value {
    pub(super) fn raw(&self) -> &str {
        match self {
            Self::BlockSpacing(value) => value.raw(),
            Self::Direct(v)
            | Self::Text(v)
            | Self::Side(v, _)
            | Self::Gap(v, _)
            | Self::Flex(v, _)
            | Self::Background(v)
            | Self::Backdrop(v, _)
            | Self::Border(v, _)
            | Self::BorderSides(v, _, _) => v,
        }
    }
    pub(super) fn compute(&self, variables: &crate::css_variables::Computed) -> Option<String> {
        if let Self::BlockSpacing(value) = self {
            let value = value.compute(variables)?;
            // Keep authored cell units. Large logical pixel/font gutters would
            // otherwise stack several empty rows around ordinary terminal text.
            return Some(if value.ends_with("ch") {
                value
            } else {
                super::lengths::spacing_capped(&value, true, 1)
                    .map_or(value, |rows| format!("{rows}ch"))
            });
        }
        if let Self::Text(text) = self {
            if !text.to_ascii_lowercase().contains("var(") {
                return Some(text.clone());
            }
            let substituted = crate::css_variables::resolve(text, variables)?;
            return crate::css_rules::value(&substituted);
        }
        if let Self::Backdrop(text, page) = self {
            // An address keeps its capitals.
            return Some(if text.to_ascii_lowercase().contains("var(") {
                backdrop(&crate::css_variables::resolve(text, variables)?, *page)
            } else {
                backdrop(text, *page)
            });
        }
        let value = if self.raw().to_ascii_lowercase().contains("var(") {
            let substituted = crate::css_variables::resolve(self.raw(), variables)?;
            crate::css_rules::value(&substituted)?.to_ascii_lowercase()
        } else {
            self.raw().to_ascii_lowercase()
        };
        match self {
            Self::Direct(_) | Self::Text(_) => Some(value),
            Self::BlockSpacing(_) | Self::Backdrop(..) => {
                unreachable!("handled before resolving the raw value")
            }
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
                let words = border_words(&value);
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
                let words = border_words(&value);
                match words.as_slice() {
                    [a] => Some((*a).into()),
                    [a, b] => Some(if *side == 0 { *a } else { *b }.into()),
                    _ => None,
                }
            }
        }
    }
}
pub(super) fn valid_keyword(name: &str, value: &str) -> bool {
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
pub(super) fn declarations(text: &str) -> Vec<(String, Value, bool)> {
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
        if name == "content" {
            result.push((name, Value::Text(value), important));
        } else if matches!(name.as_str(), "list-style" | "text-decoration") {
            // One name with the longhand, so that the stronger rule wins between the two.
            let longhand = if name == "list-style" {
                "list-style-type"
            } else {
                "text-decoration-line"
            };
            result.push((longhand.into(), Value::Direct(value), important));
        } else if name == "background-image" {
            result.push((name, Value::Backdrop(value, false), important));
        } else if name == "background" {
            result.push((
                "background-image".into(),
                Value::Backdrop(value.clone(), false),
                important,
            ));
            result.push((
                "background-size".into(),
                Value::Direct(backdrop_size(&value).into()),
                important,
            ));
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
        } else if matches!(name.as_str(), "place-items" | "place-self") {
            let part = &name["place-".len()..];
            result.push((
                format!("align-{part}"),
                Value::Gap(value.clone(), 0),
                important,
            ));
            result.push((format!("justify-{part}"), Value::Gap(value, 1), important));
        } else if let Some((base, sides)) = logical(&name) {
            // Layout is left to right and top to bottom, so logical edges are physical ones.
            for (index, side) in sides.iter().enumerate() {
                let name = if base == "inset" {
                    (*side).to_owned()
                } else {
                    format!("{base}-{side}")
                };
                // `a b` sets the start and the end; one value sets both.
                let value = if sides.len() == 1 {
                    Value::Direct(value.clone())
                } else {
                    Value::Side(value.clone(), if index == 0 { 0 } else { 1 })
                };
                let value = if base != "inset" && matches!(*side, "top" | "bottom") {
                    Value::BlockSpacing(Box::new(value))
                } else {
                    value
                };
                result.push((name, value, important));
            }
        } else if name == "inset" {
            for (index, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
                result.push(((*side).into(), Value::Side(value.clone(), index), important));
            }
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
                | "cursor"
                | "position"
                | "top"
                | "bottom"
                | "left"
                | "right"
                | "transform"
                | "white-space"
                | "text-wrap"
                | "text-transform"
                | "list-style-type"
                | "overflow"
                | "overflow-x"
                | "overflow-y"
                | "clear"
                | "table-layout"
                | "columns"
                | "column-count"
                | "opacity"
                | "pointer-events"
                | "aspect-ratio"
                | "z-index"
                | "text-align"
                | "font-style"
                | "text-decoration-line"
                | "float"
                | "color"
                | "fill"
                | "stroke"
                | "background-color"
                | "background-size"
                | "background"
                | "grid-template-columns"
                | "grid-template-rows"
                | "grid-auto-flow"
                | "grid-template-areas"
                | "grid-template"
                | "grid-area"
                | "align-items"
                | "align-self"
                | "justify-items"
                | "justify-self"
                | "order"
                | "grid-row"
                | "grid-row-start"
                | "grid-row-end"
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
                | "font-size"
                | "box-sizing"
                | "width"
                | "min-width"
                | "max-width"
                | "height"
                | "min-height"
                | "max-height"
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

/// The physical sides that a logical margin, padding or inset property names.
fn logical(name: &str) -> Option<(&'static str, &'static [&'static str])> {
    let (base, rest) = ["margin", "padding", "inset"]
        .into_iter()
        .find_map(|base| Some((base, name.strip_prefix(base)?)))?;
    let sides: &[&str] = match rest {
        "-inline" => &["left", "right"],
        "-inline-start" => &["left"],
        "-inline-end" => &["right"],
        "-block" => &["top", "bottom"],
        "-block-start" => &["top"],
        "-block-end" => &["bottom"],
        _ => return None,
    };
    Some((base, sides))
}

/// The size that a `background` shorthand gives its picture.
fn backdrop_size(value: &str) -> &'static str {
    let value = value.to_ascii_lowercase();
    let after = value
        .rsplit_once('/')
        .map_or("", |(_, size)| size.trim_start());
    ["cover", "contain"]
        .into_iter()
        .find(|word| after.starts_with(word))
        .unwrap_or("auto")
}

/// The address of the first picture of a background, or nothing.
fn backdrop(value: &str, page: bool) -> String {
    const LONGEST: usize = 131_072;
    let Some(start) = value.to_ascii_lowercase().find("url(") else {
        return String::new();
    };
    let rest = value[start + 4..].trim_start();
    let address = match rest.chars().next() {
        Some(quote @ ('"' | '\'')) => rest[1..].split(quote).next(),
        _ => rest.split(')').next(),
    };
    let address = address.unwrap_or("").trim();
    let lower = address.get(..8).unwrap_or(address).to_ascii_lowercase();
    let whole = ["http://", "https://", "data:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme));
    if address.len() > LONGEST || address.contains('\\') || !(whole || page) {
        return String::new();
    }
    address.to_owned()
}
/// Marks the pictures of a `style` attribute as relative to the page.
pub(super) fn of_the_page(
    mut declarations: Vec<(String, Value, bool)>,
) -> Vec<(String, Value, bool)> {
    for (_, value, _) in &mut declarations {
        if let Value::Backdrop(_, page) = value {
            *page = true;
        }
    }
    declarations
}
