use super::*;

impl Sheet {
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
    pub(super) fn style_unfiltered(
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

    pub(super) fn finish_style(element: ElementRef<'_>, mut style: Style, hide: bool) -> Style {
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
