use super::*;

/// Where a declaration stands in the cascade; the greatest wins.
type Rank = (bool, u8, u8, u32, usize, usize);
/// The winning declaration of each property an element has one for.
type Cascaded<'a> = HashMap<&'a str, (Rank, &'a Value)>;

fn apply<'a>(
    values: &mut Cascaded<'a>,
    declarations: &'a [(String, Value, bool)],
    specificity: u32,
    order: usize,
    layered: bool,
    context: u8,
) {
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
        if values
            .get(name.as_str())
            .is_none_or(|(old, _)| rank >= *old)
        {
            values.insert(name, (rank, value));
        }
    }
}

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
            // The preview of a card, beside the link that is its title.
            style.preview = style.backdrop.is_some()
                && style.backdrop_fits
                && !style.hidden
                && !style.positioned_outside_flow
                && has_visible_twin(element);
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
    /// Rules whose rightmost compound could match, in source order.
    fn candidates(&self, element: ElementRef<'_>) -> Vec<usize> {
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
        candidates
    }
    /// The style of `::before` or `::after`, for an element whose rules give it some content.
    pub(crate) fn generated(
        &self,
        element: ElementRef<'_>,
        style: &Style,
        after: bool,
    ) -> Option<Style> {
        let sheet = self.generated[usize::from(after)].as_deref()?;
        // Resets name every element, so look for content before computing a whole style.
        sheet
            .candidates(element)
            .into_iter()
            .map(|order| &sheet.rules[order])
            .any(|rule| {
                rule.declarations.iter().any(|(name, ..)| name == "content")
                    && rule.selector.matches(&element)
            })
            .then(|| sheet.style_unfiltered(element, style, false, &[]))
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
        let popped = element.value().attr("data-metis-popover").is_some();
        let mut style = Style {
            positioned_outside_flow: popped,
            // UA rules: `[popover]:not(:popover-open)` and a closed `<dialog>` are
            // display:none until an author rule or script says otherwise.
            hidden: hidden.is_some()
                || element.value().attr("popover").is_some() && !popped
                || (element.value().name() == "dialog" && element.value().attr("open").is_none()),
            color: match element.value().name() {
                "font" => attribute_color(element, "color"),
                "body" => attribute_color(element, "text"),
                _ => None,
            }
            .or_else(|| parent.color.clone()),
            paints: parent.paints.clone(),
            invisible: parent.invisible,
            pointer: parent.pointer,
            no_marker: parent.no_marker,
            list_style: match (element.value().name(), element.value().attr("type")) {
                ("ol" | "ul" | "li", Some(kind)) => {
                    ListStyle::from_attribute(kind).unwrap_or(parent.list_style)
                }
                ("ol", _) => ListStyle::Decimal,
                ("ul" | "menu", _) => ListStyle::Bullet,
                _ => parent.list_style,
            },
            transform: match element.value().name() {
                "button" | "input" | "select" | "textarea" => Transform::None,
                _ => parent.transform,
            },
            bold: parent.bold
                || matches!(
                    element.value().name(),
                    "b" | "strong" | "th" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                ),
            italic: parent.italic
                || matches!(element.value().name(), "em" | "i" | "cite" | "dfn" | "var"),
            underline: parent.underline || matches!(element.value().name(), "u" | "ins"),
            strike: parent.strike || matches!(element.value().name(), "s" | "del" | "strike"),
            text_align: match (element.value().name(), element.value().attr("align")) {
                ("center", _) => 1,
                ("table", _) => 0,
                ("p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6", Some(align)) => {
                    match align.to_ascii_lowercase().as_str() {
                        "center" => 1,
                        "right" => 2,
                        _ => 0,
                    }
                }
                _ => parent.text_align,
            },
            white_space: match element.value().name() {
                "pre" => WhiteSpace::Preserve,
                "textarea" => WhiteSpace::PreserveWrap,
                _ => parent.white_space,
            },
            nowrap: parent.nowrap && !matches!(element.value().name(), "pre" | "textarea"),
            background: match element.value().name() {
                "body" | "table" | "thead" | "tbody" | "tfoot" | "tr" | "td" | "th" => {
                    attribute_color(element, "bgcolor")
                }
                _ => None,
            }
            .or_else(|| parent.background.clone()),
            // The browser's own indents, at half their width.
            margin: match element.value().name() {
                "blockquote" | "dd" => [0, 0, 0, 2],
                _ => [0; 4],
            },
            ..Style::default()
        };
        let inline = element
            .value()
            .attr("style")
            .filter(|_| inline_allowed)
            .map(|text| super::declarations::of_the_page(declarations(text)));
        // Borrowed from the rules: a page applies hundreds of thousands of declarations.
        let mut values = Cascaded::new();
        if !self.rules.is_empty() {
            for order in self.candidates(element) {
                let rule = &self.rules[order];
                if !rule.declarations.is_empty() && rule.selector.matches(&element) {
                    apply(
                        &mut values,
                        &rule.declarations,
                        rule.specificity,
                        order,
                        rule.layered,
                        1,
                    );
                }
            }
        }
        for &(sheet, context) in contexts {
            for (index, boundary) in &sheet.index.boundary {
                let rule = &sheet.rules[*index];
                if let Some(rank) = boundary.rank(&rule.selector, element, context) {
                    apply(
                        &mut values,
                        &rule.declarations,
                        rule.specificity,
                        *index,
                        rule.layered,
                        rank,
                    );
                }
            }
        }
        if let Some(inline) = &inline {
            apply(&mut values, inline, 1 << 24, self.rules.len(), false, 1);
        }
        // Most elements on a long article have no matching declarations.
        // Inheritance and HTML presentation hints still apply to these nodes.
        if values.is_empty() {
            style.variables = parent.variables.clone();
            return Self::finish_style(element, style, false);
        }
        let mut own: Vec<(&str, &str)> = values
            .iter()
            .filter(|(name, _)| name.starts_with("--"))
            .map(|(name, (_, value))| (*name, value.raw()))
            .collect();
        own.sort_unstable();
        style.variables = if own.is_empty() {
            parent.variables.clone()
        } else {
            self.variables.compute(&parent.variables, &own)
        };
        let values = values
            .into_iter()
            .filter(|(name, _)| !name.starts_with("--"))
            .filter_map(|(name, (_, value))| {
                let value = value.compute(&style.variables)?;
                let columns = self.viewport.columns;
                let value = super::lengths::without_viewport_units(name, value, columns);
                Some((name.to_owned(), value))
            })
            .collect::<HashMap<_, _>>();
        // The "visually hidden" idiom (absolute, 1px by 1px, clipped) keeps text for
        // screen readers. Cells cannot clip, so a 1px width would stack the label one
        // character per line; lay such text out normally instead.
        let mut values = values;
        let mut visually_hidden_duplicate = false;
        let tiny = |name: &str| {
            values
                .get(name)
                .and_then(|v| super::lengths::fixed_pixels(v))
                .is_some_and(|n| (0.0..=1.0).contains(&n))
        };
        if values
            .get("position")
            .is_some_and(|p| matches!(p.as_str(), "absolute" | "fixed"))
            && tiny("width")
            && tiny("height")
        {
            values.remove("width");
            values.remove("height");
            style.tucked = true;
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
            visually_hidden_duplicate |= spoken_only(element);
        }
        // `height: 0` with clipping overflow is the collapsed-dropdown idiom: nothing
        // inside can be seen. A padding-box ratio hack has non-zero padding instead.
        let zero = |name: &str| {
            values
                .get(name)
                .is_none_or(|v| super::lengths::fixed_pixels(v) == Some(0.0))
        };
        let clips = |side: &str| {
            ["overflow", side].iter().any(|n| {
                values.get(*n).is_some_and(|v| {
                    v.split_whitespace()
                        .next_back()
                        .is_some_and(|w| matches!(w, "hidden" | "clip" | "auto" | "scroll"))
                })
            })
        };
        // An item that starts from nothing and grows (`flex: 1; width: 0`) is not a closed one.
        let grows = values
            .get("flex-grow")
            .or_else(|| values.get("flex"))
            .and_then(|v| v.split_whitespace().next()?.parse::<f32>().ok())
            .is_some_and(|n| n > 0.0);
        let shut = |size: &str, least: &str, overflow: &str, padding: [&str; 2]| {
            clips(overflow)
                && values.contains_key(size)
                && [size, least, padding[0], padding[1]].into_iter().all(zero)
        };
        let collapsed = !grows
            && (shut(
                "height",
                "min-height",
                "overflow-y",
                ["padding-top", "padding-bottom"],
            ) || shut(
                "width",
                "min-width",
                "overflow-x",
                ["padding-left", "padding-right"],
            ));
        // A height of nothing that a least height overrules says nothing.
        if values.contains_key("height") && zero("height") && !zero("min-height") {
            values.remove("height");
        }
        let column = values
            .get("flex-direction")
            .is_some_and(|v| v.starts_with("column"))
            || values.get("flex-flow").is_some_and(|v| {
                v.split_whitespace()
                    .next()
                    .is_some_and(|first| first.starts_with("column"))
            });
        let flex_display = values.get("display").is_some_and(|v| v.contains("flex"));
        let column_reverse = values
            .get("flex-direction")
            .is_some_and(|v| v == "column-reverse")
            || values.get("flex-flow").is_some_and(|v| {
                v.split_whitespace()
                    .next()
                    .is_some_and(|first| first == "column-reverse")
            });
        let transparent = values
            .get("opacity")
            .is_some_and(|v| v.trim().trim_end_matches('%').parse::<f32>() == Ok(0.0));
        // A closed dialog or menu that a page only fades out: nothing to see, nothing to click.
        let clear = transparent
            && values
                .get("position")
                .is_some_and(|v| matches!(v.as_str(), "absolute" | "fixed"));
        let faded = clear && values.get("pointer-events").is_some_and(|v| v == "none");
        // Laid unseen over the box or dot that the page draws in its place.
        style.tucked |= clear && element.value().name() == "input";
        let icons = values.get("font-family").is_some_and(|v| icon_font(v));
        style.spot = script_spot(&values, element.value().attr("style"));
        let offscreen = style.spot.is_none() && is_offscreen(&values);
        style.thin = ["width", "height"].map(|name| {
            (values.get(name))
                .and_then(|value| lengths::fixed_pixels(value))
                .is_some_and(|size| size > 0.0 && size <= 3.0)
        });
        style.holds_positioned = values.get("position").is_some_and(|v| v != "static")
            || values.get("transform").is_some_and(|v| v != "none");
        // Text of no size is a label for assistive technology. The box was measured for the icon
        // that covers it, so the words would wrap one by one in there.
        let sizeless = values.get("font-size").is_some_and(|v| {
            v.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%')
                .parse::<f32>()
                == Ok(0.0)
        }) && !element.children().any(|child| child.value().is_element());
        // HashMap order differs per process; some declarations (display, float, width...)
        // interact, so apply them in a fixed order or the same page lays out differently each run.
        let mut ordered: Vec<(String, String)> = values.into_iter().collect();
        ordered.sort();
        properties::apply_declarations(&mut style, ordered, parent, until_found);
        // A negative margin beside equal padding only widens what can be pressed: both layouts
        // leave the two out.
        style.padding[0] = style.padding[0].saturating_sub(style.pulled[0]);
        style.padding[2] = style.padding[2].saturating_sub(style.pulled[1]);
        // Words that fade in are still read; the frame and fill of a see-through box are not
        // drawn, so they take no rows either.
        if transparent {
            style.borders = Default::default();
            style.background.clone_from(&parent.background);
        }
        // Icon fonts (Material Icons, Font Awesome...) draw glyphs from ligature text such as
        // "arrow_drop_down" that a terminal would print literally.
        if icons || offscreen || faded {
            style.hidden = true;
        }
        if sizeless {
            (style.width, style.max_width, style.height) = (None, None, None);
        }
        if column {
            // The direction only reorders the children of a flex container.
            style.column_reverse = column_reverse && flex_display;
            style.flex = false;
            style.flex_column = flex_display;
        }
        Self::finish_style(element, style, collapsed || visually_hidden_duplicate)
    }

    pub(super) fn finish_style(element: ElementRef<'_>, mut style: Style, hide: bool) -> Style {
        if matches!(element.value().name(), "img" | "video" | "svg") {
            let pixels = |name: &str| {
                let text = element.value().attr(name)?.trim().trim_end_matches("px");
                text.parse::<f32>()
                    .ok()
                    .filter(|n| (1.0..=16384.0).contains(n))
            };
            let (width, height) = (pixels("width"), pixels("height"));
            let cells = |n: f32| Length::Cells((n / 10.0).ceil() as usize);
            let picture = &mut style.picture;
            picture.ratio = picture.ratio.or(width.zip(height).map(|(w, h)| w / h));
            picture.width.get_or_insert(width.map(cells));
            picture.height.get_or_insert(height.map(cells));
            if element.value().name() == "svg" {
                let view: Option<Vec<f32>> = element.value().attr("viewBox").and_then(|view| {
                    view.split([' ', ',', '\n', '\t'])
                        .filter(|part| !part.is_empty())
                        .take(5)
                        .map(|part| part.parse::<f32>().ok().filter(|n| n.is_finite()))
                        .collect()
                });
                if let Some(&[_, _, w, h]) = view.as_deref() {
                    if w > 0.0 && h > 0.0 {
                        picture.ratio = Some(w / h);
                    }
                }
            }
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
        // An absolutely positioned box that is not visible (a closed dropdown) takes
        // no space in flow, so there is nothing to reserve rows for.
        // A flex wrapper holding only a short label inside a link or button (the
        // `<a><span class=content>Label</span></a>` pattern) would otherwise push the
        // numbered marker onto a line of its own; lay it out inline instead. One laid over a
        // picture (how long a video is) is a box of its own.
        let action = || {
            std::iter::once(element)
                .chain(element.ancestors().filter_map(ElementRef::wrap))
                .find(|a| matches!(a.value().name(), "a" | "button"))
        };
        let over_picture = |action: ElementRef<'_>| {
            style.positioned_outside_flow
                && action
                    .descendants()
                    .filter_map(ElementRef::wrap)
                    .take(32)
                    .any(|e| e.value().name() == "img")
        };
        if (style.flex || style.grid)
            && !style.hidden
            && action().is_some_and(|action| !over_picture(action))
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

/// Hidden text a sighted reader never misses: a jump link for keyboard users, a heading that
/// only helps a screen reader find its place, or the spoken name of a region around it.
fn spoken_only(element: ElementRef<'_>) -> bool {
    let el = element.value();
    let jump = el.name() == "a" && el.attr("href").is_some_and(|href| href.starts_with('#'));
    let heading = matches!(el.name(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6");
    let names_region = el.attr("id").is_some_and(|id| {
        element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .take(4)
            .any(|parent| {
                parent
                    .value()
                    .attr("aria-labelledby")
                    .is_some_and(|names| names.split_whitespace().any(|name| name == id))
                    && !matches!(parent.value().name(), "a" | "button" | "input" | "select")
            })
    });
    // Neither seen nor read out: the value a drawn control sends with its form, a letter that a
    // script measures.
    let for_nobody = el.attr("aria-hidden") == Some("true")
        || matches!(el.attr("role"), Some("presentation" | "none"));
    // A clause hung on the label of a link for the voice alone ("; opens a new tab").
    let clause = crate::html_tree::text(element)
        .trim_start()
        .starts_with([';', ','])
        && element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .take(4)
            .any(|parent| matches!(parent.value().name(), "a" | "button"));
    jump || heading || names_region || for_nobody || clause
}

/// A colour given by an attribute of old markup, where the `#` may be missing.
fn attribute_color(element: ElementRef<'_>, name: &str) -> Option<String> {
    let value = element.value().attr(name)?.trim();
    if value.len() > 40 {
        return None;
    }
    let bare = value.len() == 6 && value.bytes().all(|b| b.is_ascii_hexdigit());
    let value = if bare {
        format!("#{value}")
    } else {
        value.to_ascii_lowercase()
    };
    crate::colors::rgb(&value).is_some().then_some(value)
}
