use super::*;

impl Layout {
    /// A real flex row: basis, grow, shrink, wrap and justify-content.
    pub(super) fn flex_row(
        &mut self,
        children: &[ElementRef<'_>],
        styles: &[crate::css::Style],
        style: &crate::css::Style,
        depth: usize,
    ) -> Result<()> {
        struct Item {
            basis: usize,
            min: usize,
            max: usize,
            grow: f32,
            shrink: f32,
            auto_left: bool,
            auto_right: bool,
            valign: crate::css::Align,
            /// Width its words would take unwrapped.
            natural: usize,
            /// Margins, padding and borders outside the content width.
            extras: usize,
            /// For an item that holds only pictures, the cells they paint. Known only
            /// in a row that squeezes something: finding out walks the whole item.
            picture: Option<usize>,
        }
        /// Below this many cells a column of prose reads as a stack of words.
        const SQUEEZED: usize = 30;
        let available = self.width.saturating_sub(self.left).max(1);
        let mut gap = style.column_gap.min(available / 4);
        let mut items = Vec::with_capacity(children.len());
        for (child, child_style) in children.iter().zip(styles) {
            let mut budget = 2000;
            let (intrinsic_min, intrinsic_max, _) =
                self.intrinsic(*child, style, depth, &mut budget);
            let extras = child_style.margin[1]
                + child_style.margin[3]
                + if child_style.border_box {
                    0
                } else {
                    child_style.padding[1]
                        + child_style.padding[3]
                        + child_style.borders[1].cells()
                        + child_style.borders[3].cells()
                };
            let outer = |length: crate::css::Length| length.resolve(available) + extras;
            let basis = match child_style.flex_basis.or(child_style.width) {
                Some(length) => outer(length),
                None => intrinsic_max,
            };
            // `min-width: 0` lets a browser squeeze an item to nothing while its pixel
            // sizes still fit; cells are far coarser, so keep the longest word whole.
            let mut min = match child_style.min_width {
                Some(length) if length.resolve(available) > 0 => outer(length),
                Some(_) => intrinsic_min.min(basis.max(1)) + extras,
                // An explicit width never chops a word: keep the longest one whole,
                // up to a dozen cells, whatever the CSS pixel size says.
                None if child_style.width.is_some() => intrinsic_min.min(basis.max(WORD_FLOOR)),
                None => intrinsic_min,
            };
            let max = child_style.max_width.map_or(usize::MAX, outer);
            // An icon-only action paints its label in the terminal, so its CSS
            // icon size must not squeeze that text into a few cells.
            let icon_action = matches!(child.value().name(), "a" | "button")
                && crate::html_tree::text(*child).trim().is_empty()
                && action_label_for(*child).is_some();
            let basis = if icon_action {
                min = intrinsic_min;
                basis.max(intrinsic_max)
            } else {
                basis
            };
            // An image paints its alt text in cells; a 24px avatar must not wrap the
            // label one character per line.
            if matches!(child.value().name(), "img" | "video") {
                min = min.max(intrinsic_min);
            }
            // A nested row that does not wrap (a navigation bar) and fits the line by itself is
            // not squeezed until its labels wrap: its neighbours move to the next line instead.
            if child_style.flex && !child_style.flex_wrap && child_style.width.is_none() {
                min = min.max(basis.min(available));
            }
            min = min.min(max).min(available);
            items.push(Item {
                basis: basis.clamp(min.max(1), max.max(1)).min(available.max(1)),
                min: min.max(1),
                max,
                grow: child_style.flex_grow,
                shrink: child_style.flex_shrink.unwrap_or(1.0),
                auto_left: child_style.auto_margin_left,
                auto_right: child_style.auto_margin_right,
                valign: child_style.align_self.unwrap_or(style.align_items),
                natural: intrinsic_max + extras,
                extras,
                picture: None,
            });
        }
        // A page reserves a wide pixel box for a photograph that a terminal
        // paints as a few cells. Hand the rest to the text it is squeezing.
        let squeezed =
            |i: &Item| i.picture.is_none() && i.basis < i.natural.min(i.max).min(SQUEEZED);
        if items.iter().any(squeezed) {
            for (item, child) in items.iter_mut().zip(children) {
                item.picture = self.picture_cells(*child).map(|cells| cells + item.extras);
            }
        }
        if items.iter().any(squeezed) {
            let mut freed = 0;
            for item in &mut items {
                let Some(cells) = item.picture.filter(|&cells| cells < item.basis) else {
                    continue;
                };
                freed += item.basis - cells;
                item.basis = cells;
                item.min = item.min.min(cells);
                item.grow = 0.0;
            }
            for item in &mut items {
                if squeezed(item) {
                    let add = (item.natural.min(item.max).min(available) - item.basis).min(freed);
                    item.basis += add;
                    freed -= add;
                }
            }
        }
        // Padding under half a cell, or a gap left to `justify-content`, would run the words of
        // two neighbours together. Boxes with an edge or a fill are apart already.
        let bare = |style: &crate::css::Style| {
            style.margin[1] + style.margin[3] + style.padding[1] + style.padding[3] == 0
                && style.borders.iter().all(|side| side.cells() == 0)
        };
        // A link's own padding is painted behind its label, not before its number.
        let touching = (1..items.len()).any(|next| {
            // Single characters side by side are a word cut into boxes, or icons.
            items[next - 1].natural > 1
                && items[next].natural > 1
                && bare(&styles[next - 1])
                && (bare(&styles[next]) || children[next].value().name() == "a")
        });
        if gap == 0
            && touching
            // A gap alone must not break a row that fits; one that breaks anyway gets it too.
            && {
                let used: usize = items.iter().map(|item| item.basis).sum();
                used + items.len() <= available + 1 || used > available
            }
        {
            gap = 1;
        }
        // Group into lines. Terminals cannot scroll horizontally, so a row that
        // cannot fit even at minimum sizes wraps like `flex-wrap: wrap`.
        let total_basis: usize =
            items.iter().map(|i| i.basis).sum::<usize>() + gap * items.len().saturating_sub(1);
        let total_min: usize =
            items.iter().map(|i| i.min).sum::<usize>() + gap * items.len().saturating_sub(1);
        let one_line = if style.flex_wrap {
            total_basis <= available
        } else {
            total_basis <= available || total_min <= available
        };
        let mut lines: Vec<std::ops::Range<usize>> = Vec::new();
        if one_line {
            lines.push(0..items.len());
        } else {
            let mut start = 0;
            let mut used = 0;
            for (index, item) in items.iter().enumerate() {
                let needed = item.basis + if index > start { gap } else { 0 };
                if index > start && used + needed > available {
                    lines.push(start..index);
                    start = index;
                    used = item.basis;
                } else {
                    used += needed;
                }
            }
            lines.push(start..items.len());
        }
        for (line_index, range) in lines.into_iter().enumerate() {
            let line = &mut items[range.clone()];
            let count = line.len();
            let gaps = gap * count.saturating_sub(1);
            let mut sizes: Vec<usize> = line.iter().map(|i| i.basis).collect();
            let used: usize = sizes.iter().sum::<usize>() + gaps;
            if used < available {
                let mut free = available - used;
                let mut frozen = vec![false; count];
                for _ in 0..count {
                    let weight: f32 = (0..count)
                        .filter(|&i| !frozen[i] && line[i].grow > 0.0 && sizes[i] < line[i].max)
                        .map(|i| line[i].grow)
                        .sum();
                    if weight <= 0.0 || free == 0 {
                        break;
                    }
                    let pool = free;
                    for i in 0..count {
                        if frozen[i] || line[i].grow <= 0.0 || sizes[i] >= line[i].max {
                            continue;
                        }
                        let share = (pool as f32 * line[i].grow / weight).floor() as usize;
                        let add = share.min(line[i].max - sizes[i]).min(free);
                        sizes[i] += add;
                        free -= add;
                        if sizes[i] >= line[i].max {
                            frozen[i] = true;
                        }
                    }
                    // Hand out the rounding remainder one cell at a time.
                    for i in 0..count {
                        if free == 0 {
                            break;
                        }
                        if line[i].grow > 0.0 && sizes[i] < line[i].max {
                            sizes[i] += 1;
                            free -= 1;
                        }
                    }
                }
            } else if used > available {
                let mut deficit = used - available;
                let mut frozen = vec![false; count];
                for _ in 0..count {
                    let weight: f32 = (0..count)
                        .filter(|&i| !frozen[i] && sizes[i] > line[i].min)
                        .map(|i| line[i].shrink * sizes[i] as f32)
                        .sum();
                    if weight <= 0.0 || deficit == 0 {
                        break;
                    }
                    let pool = deficit;
                    for i in 0..count {
                        if frozen[i] || sizes[i] <= line[i].min {
                            continue;
                        }
                        let share = (pool as f32 * line[i].shrink * sizes[i] as f32 / weight).ceil()
                            as usize;
                        let cut = share.min(sizes[i] - line[i].min).min(deficit);
                        sizes[i] -= cut;
                        deficit -= cut;
                        if sizes[i] <= line[i].min {
                            frozen[i] = true;
                        }
                    }
                }
                // Last resort for rigid items: trim the widest cells.
                while deficit > 0 {
                    let Some((i, _)) = sizes
                        .iter()
                        .enumerate()
                        .filter(|(_, w)| **w > 1)
                        .max_by_key(|(_, w)| **w)
                    else {
                        break;
                    };
                    sizes[i] -= 1;
                    deficit -= 1;
                }
            }
            let mut leftover = available.saturating_sub(sizes.iter().sum::<usize>() + gaps);
            let mut places: Vec<Place> = line
                .iter()
                .map(|item| Place {
                    halign: None,
                    valign: item.valign,
                })
                .collect();
            // Auto margins absorb free space before `justify-content` sees it.
            let autos: usize = line
                .iter()
                .map(|item| usize::from(item.auto_left) + usize::from(item.auto_right))
                .sum();
            if autos > 0 && leftover > 0 {
                let (share, mut extra) = (leftover / autos, leftover % autos);
                for (index, item) in line.iter().enumerate() {
                    let sides = usize::from(item.auto_left) + usize::from(item.auto_right);
                    if sides == 0 {
                        continue;
                    }
                    let bonus = extra.min(sides);
                    extra -= bonus;
                    sizes[index] += share * sides + bonus;
                    places[index].halign = match (item.auto_left, item.auto_right) {
                        (true, true) => Some(1),
                        (true, false) => Some(2),
                        _ => None,
                    };
                }
                leftover = 0;
            }
            use crate::css::Justify;
            let justify = match (style.reverse, style.justify) {
                (true, Justify::Start) => Justify::End,
                (true, Justify::End) => Justify::Start,
                (_, other) => other,
            };
            let (offset, separator) = match justify {
                Justify::Center => (leftover / 2, gap),
                Justify::End => (leftover, gap),
                Justify::Between if count > 1 => (0, gap + leftover / (count - 1)),
                Justify::Around => (leftover / (2 * count), gap + leftover / count),
                Justify::Evenly => (leftover / (count + 1), gap + leftover / (count + 1)),
                _ => (0, gap),
            };
            if line_index > 0 {
                self.boundary()?;
                for _ in 0..style.row_gap {
                    self.flush()?;
                }
            }
            let cells: Vec<ElementRef<'_>> = children[range.clone()].to_vec();
            self.fill_items.extend(cells.iter().map(|cell| cell.id()));
            let left = self.left;
            self.left += offset;
            let result = self.columns(
                std::iter::once((&cells[..], style)),
                depth,
                sizes,
                &" ".repeat(separator),
                0,
                Cells {
                    places: &places,
                    ..Cells::default()
                },
            );
            self.left = left;
            self.fill_items
                .truncate(self.fill_items.len() - cells.len());
            result?;
        }
        Ok(())
    }
    /// Consecutive `float` or `inline-flex` siblings (navigation lists, card rows, filter
    /// chips, image strips) sit side by side and wrap like a flex row; everything else flows as usual.
    /// Mixed text and floats (a picture inside a paragraph) is left to inline flow.
    pub(super) fn float_runs(
        &mut self,
        node: NodeRef<'_, Node>,
        style: &crate::css::Style,
        depth: usize,
    ) -> Result<bool> {
        if node
            .children()
            .any(|child| matches!(child.value(), Node::Text(text) if !text.trim().is_empty()))
        {
            return Ok(false);
        }
        let mut kids: Vec<(ElementRef<'_>, crate::css::Style)> = Vec::new();
        for child in node
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|child| !skips_layout(*child))
        {
            let child_style = self.sheet.style_allowed(
                child,
                style,
                self.policy
                    .inline(child.value().attr("style").unwrap_or(""), false, true, None),
            );
            if child_style.hidden {
                continue;
            }
            if kids.len() == 1024 {
                return Ok(false);
            }
            kids.push((child, child_style));
        }
        let floated = |s: &crate::css::Style| {
            (s.float_side != 0 || s.inline_box && s.block == Some(true))
                && !s.positioned_outside_flow
        };
        let has_run = kids
            .windows(2)
            .any(|pair| floated(&pair[0].1) && floated(&pair[1].1));
        if !has_run {
            return Ok(false);
        }
        let first_float = self.floats.len();
        let mut index = 0;
        while index < kids.len() {
            if !floated(&kids[index].1) {
                self.walk(*kids[index].0, depth, style)?;
                index += 1;
                continue;
            }
            let end = (index..kids.len())
                .find(|&i| !floated(&kids[i].1))
                .unwrap_or(kids.len());
            let run = &kids[index..end];
            if run.len() == 1 || self.floats_beside_text(run, kids.get(end), style, depth) {
                for (element, _) in run {
                    self.walk(**element, depth, style)?;
                }
            } else {
                let elements: Vec<_> = run.iter().map(|(e, _)| *e).collect();
                let styles: Vec<_> = run.iter().map(|(_, s)| s.clone()).collect();
                let mut row = style.clone();
                row.flex = true;
                row.flex_wrap = true;
                row.column_gap = 0;
                row.align_items = crate::css::Align::Start;
                row.justify = if run.iter().all(|(_, s)| s.float_side == 2) {
                    crate::css::Justify::End
                } else {
                    crate::css::Justify::Start
                };
                let (left, width) = (self.left, self.width);
                (self.left, self.width) = self.room_beside_floats()?;
                let result = self.flex_row(&elements, &styles, &row, depth);
                (self.left, self.width) = (left, width);
                result?;
            }
            index = end;
        }
        self.clear_own(first_float, false)?;
        Ok(true)
    }
}

impl Layout {
    /// The cells an element paints when it holds pictures and nothing else: each
    /// image's alt text (cut short) behind a link marker.
    fn picture_cells(&self, element: ElementRef<'_>) -> Option<usize> {
        if !crate::html_tree::text(element).trim().is_empty() {
            return None;
        }
        // A search box has no words either; a control needs its full width.
        let control = element
            .descendants()
            .filter_map(ElementRef::wrap)
            .any(|child| {
                matches!(
                    child.value().name(),
                    "input" | "select" | "textarea" | "button" | "form" | "video" | "table"
                )
            });
        if control {
            return None;
        }
        element
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter(|child| child.value().name() == "img")
            .map(|image| {
                if let (Some(source), true) = (
                    super::fragment::picture_source(image),
                    self.pictures.is_some(),
                ) {
                    let style = self.element_style(image, &crate::css::Style::default());
                    if let Some((columns, _)) = self.picture_box(&source, &style, None) {
                        return columns + 5;
                    }
                }
                let alt = image.value().attr("alt").unwrap_or("").trim();
                UnicodeWidthStr::width(alt).clamp(1, 12) + 5
            })
            .max()
    }
}
