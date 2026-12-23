use super::*;

#[derive(Clone)]
pub(super) enum Value {
    Direct(String),
    Side(String, usize),
    Gap(String, usize),
    Flex(String, usize),
    Background(String),
    Border(String, usize),
    BorderSides(String, usize, &'static str),
}
impl Value {
    pub(super) fn raw(&self) -> &str {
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
    pub(super) fn compute(&self, variables: &crate::css_variables::Computed) -> Option<String> {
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
        } else if matches!(name.as_str(), "margin-inline-start" | "margin-inline-end") {
            // Layout is left to right, so the logical edges are the physical ones.
            let side = if name.ends_with("start") {
                "margin-left"
            } else {
                "margin-right"
            };
            result.push((side.into(), Value::Direct(value), important));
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
                | "grid-template-rows"
                | "grid-auto-flow"
                | "grid-template-areas"
                | "grid-template"
                | "grid-area"
                | "align-items"
                | "align-self"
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
