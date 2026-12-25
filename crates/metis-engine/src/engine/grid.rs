use super::*;

impl Layout {
    /// `flex-direction: column-reverse`: block children stack from the last to the first.
    /// Loose text keeps the ordinary flow, since it has no box to move.
    fn column_reverse(
        &mut self,
        node: NodeRef<'_, Node>,
        style: &crate::css::Style,
        depth: usize,
    ) -> Result<bool> {
        if node
            .children()
            .any(|child| matches!(child.value(),Node::Text(text) if !text.trim().is_empty()))
        {
            return self.float_runs(node, style, depth);
        }
        let children: Vec<_> = node
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|child| !skips_layout(*child))
            .collect();
        if children.is_empty() || children.len() > 1024 {
            return self.float_runs(node, style, depth);
        }
        for child in children.into_iter().rev() {
            self.walk(*child, depth, style)?;
        }
        Ok(true)
    }

    pub(super) fn grid(
        &mut self,
        node: NodeRef<'_, Node>,
        style: &crate::css::Style,
        depth: usize,
    ) -> Result<bool> {
        use crate::css::Track;
        if style.column_reverse && !style.grid {
            return self.column_reverse(node, style, depth);
        }
        if !style.flex && !style.grid {
            return self.float_runs(node, style, depth);
        }
        if node
            .children()
            .any(|child| matches!(child.value(),Node::Text(text) if !text.trim().is_empty()))
        {
            return Ok(false);
        }
        let mut children: Vec<ElementRef<'_>> = Vec::new();
        let mut child_styles: Vec<crate::css::Style> = Vec::new();
        let mut positioned = Vec::new();
        // Overlays that come before the first in-flow child (a fixed header
        // bar) keep their document position instead of falling to the end.
        let mut leading = Vec::new();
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
            if children.len() + positioned.len() + leading.len() == 1024 {
                return Ok(false);
            }
            if child_style.positioned_outside_flow {
                if children.is_empty() {
                    leading.push(child);
                } else {
                    positioned.push(child);
                }
            } else {
                children.push(child);
                child_styles.push(child_style);
            }
        }
        if children.is_empty() {
            return Ok(false);
        }
        for child in leading {
            self.walk(*child, depth, style)?;
        }
        // `order` and `flex-direction: row-reverse` change visual order only.
        if child_styles.iter().any(|c| c.order != 0) || (style.flex && style.reverse) {
            let mut permutation: Vec<usize> = (0..children.len()).collect();
            permutation.sort_by_key(|&i| child_styles[i].order);
            if style.flex && style.reverse {
                permutation.reverse();
            }
            children = permutation.iter().map(|&i| children[i]).collect();
            child_styles = permutation
                .iter()
                .map(|&i| child_styles[i].clone())
                .collect();
        }
        // `grid-template-areas` + `grid-area`: each named item goes to its area's first row and
        // columns; the items are laid out row by row in that order.
        let mut area_rows: Vec<Option<usize>> = vec![None; children.len()];
        let mut area_cols: Vec<Option<(usize, usize)>> = vec![None; children.len()];
        let mut area_depth: Vec<usize> = vec![1; children.len()];
        if !style.flex && !style.grid_areas.is_empty() {
            let mut boxes: std::collections::HashMap<&str, (usize, usize, usize, usize)> =
                std::collections::HashMap::new();
            for (row, names) in style.grid_areas.iter().enumerate() {
                for (column, name) in names.iter().enumerate() {
                    if name != "." {
                        let entry = boxes.entry(name).or_insert((row, column, column, row));
                        entry.1 = entry.1.min(column);
                        entry.2 = entry.2.max(column);
                        entry.3 = entry.3.max(row);
                    }
                }
            }
            for (index, c) in child_styles.iter().enumerate() {
                if let Some(&(row, first, last, bottom)) =
                    c.grid_area.as_deref().and_then(|name| boxes.get(name))
                {
                    area_rows[index] = Some(row);
                    area_cols[index] = Some((first, last));
                    area_depth[index] = bottom - row + 1;
                }
            }
            if area_rows.iter().any(Option::is_some) {
                let mut order: Vec<usize> = (0..children.len()).collect();
                order.sort_by_key(|&i| {
                    (
                        area_rows[i].unwrap_or(usize::MAX),
                        area_cols[i].map_or(0, |c| c.0),
                    )
                });
                children = order.iter().map(|&i| children[i]).collect();
                child_styles = order.iter().map(|&i| child_styles[i].clone()).collect();
                area_rows = order.iter().map(|&i| area_rows[i]).collect();
                area_cols = order.iter().map(|&i| area_cols[i]).collect();
                area_depth = order.iter().map(|&i| area_depth[i]).collect();
            }
        }
        if style.flex && style.columns.is_none() {
            self.flex_row(&children, &child_styles, style, depth)?;
            // Keep overlay actions reachable in the terminal without reserving a track.
            for child in positioned {
                self.walk(*child, depth, style)?;
            }
            return Ok(true);
        }
        let area_columns = style.grid_areas.iter().map(Vec::len).max().unwrap_or(0);
        let mut tracks = style.columns.clone().unwrap_or_else(|| {
            let named = if area_rows.iter().any(Option::is_some) {
                area_columns
            } else {
                children.len().min(16)
            };
            vec![Track::Fraction(1); named.max(1)]
        });
        let available = self.width.saturating_sub(self.left).max(1);
        if let [Track::Auto(minimum)] = tracks[..] {
            // auto-fit / auto-fill: as many equal columns as the minimum allows.
            let gap = style.column_gap.min(available / 4);
            let minimum = minimum.resolve(available).max(1);
            let fit = (available + gap) / (minimum + gap);
            tracks = vec![Track::Fraction(1); fit.clamp(1, children.len().min(16))];
        }
        let gaps = style.column_gap * tracks.len().saturating_sub(1);
        if available < tracks.len() * 8 + gaps {
            // Columns of days or colour samples stay readable below the usual width.
            let widest = children.iter().map(|child| {
                let mut budget = 200;
                self.intrinsic(*child, style, depth, &mut budget).1
            });
            let widest = widest.max().unwrap_or(8).clamp(2, 8);
            if tracks.len() < 3 || available < tracks.len() * widest + gaps {
                tracks = vec![Track::Fraction(1)];
            }
        }
        // `grid-auto-flow: column` over explicit rows: item i goes to row i % rows and column
        // i / rows. Rows are then laid out in that order, the last ones one cell short.
        let mut row_lengths: Option<Vec<usize>> = None;
        let plain = child_styles
            .iter()
            .all(|c| c.grid_span <= 1 && c.grid_start == 0 && c.grid_end == 0);
        if style.grid
            && style.grid_flow_column
            && style.grid_rows > 0
            && plain
            && area_rows.iter().all(Option::is_none)
        {
            let rows = style.grid_rows.min(children.len());
            let columns = children.len().div_ceil(rows);
            let wanted = vec![Track::Fraction(1); columns];
            if tracks.len() != columns {
                tracks = wanted;
            }
            if available >= columns * 8 + style.column_gap * (columns - 1) {
                let order: Vec<usize> = (0..rows)
                    .flat_map(|row| (0..columns).map(move |column| column * rows + row))
                    .filter(|&index| index < children.len())
                    .collect();
                row_lengths = Some(
                    (0..rows)
                        .map(|row| {
                            (0..columns)
                                .filter(|c| c * rows + row < children.len())
                                .count()
                        })
                        .collect(),
                );
                children = order.iter().map(|&i| children[i]).collect();
                child_styles = order.iter().map(|&i| child_styles[i].clone()).collect();
            } else {
                tracks = vec![Track::Fraction(1)];
            }
        }
        // A `min-content` track takes the width its items state; with none stated it shares
        // the remainder like `1fr`. A fitted track measures its items, and leaves a readable
        // column to each of the others.
        if tracks.contains(&Track::Content) || tracks.contains(&Track::Fit) {
            let count = tracks.len();
            let fitted = tracks.iter().filter(|t| **t == Track::Fit).count();
            let others = style.column_gap * (count - 1) + 16 * (count - fitted);
            let most = available
                .saturating_sub(others)
                .max(available / 3)
                .div_ceil(fitted.max(1));
            let mut stated = vec![0usize; count];
            let pinned = |index: usize| -> usize {
                area_cols[index]
                    .map(|(first, _)| first)
                    .or_else(|| {
                        let c = &child_styles[index];
                        (c.grid_start != 0 && c.grid_span <= 1)
                            .then(|| c.grid_start.max(1) as usize - 1)
                    })
                    .unwrap_or(index % count)
                    .min(count - 1)
            };
            for (index, c) in child_styles.iter().enumerate() {
                if let Some(length) = c.width {
                    let column = pinned(index);
                    stated[column] = stated[column].max(length.resolve(available));
                } else if c.grid_span <= 1 && tracks[pinned(index)] == Track::Fit {
                    let mut budget = 2000;
                    let natural = self
                        .intrinsic(children[index], style, depth, &mut budget)
                        .1
                        .min(most);
                    let column = pinned(index);
                    stated[column] = stated[column].max(natural);
                }
            }
            for (track, width) in tracks.iter_mut().zip(stated) {
                if matches!(track, Track::Content | Track::Fit) {
                    *track = if width > 0 {
                        Track::Fixed(crate::css::Length::Cells(width))
                    } else {
                        Track::Fraction(1)
                    };
                }
            }
        }
        let count = tracks.len();
        let gap = style
            .column_gap
            .min(available.saturating_sub(count) / count.max(1));
        let content = available.saturating_sub(gap * (count - 1)).max(count);
        let fixed: usize = tracks
            .iter()
            .map(|t| match t {
                Track::Fixed(n) => n.resolve(content),
                _ => 0,
            })
            .sum();
        let fractions: usize = tracks
            .iter()
            .map(|t| match t {
                Track::Fraction(n) | Track::Share(n) => *n,
                _ => 0,
            })
            .sum();
        let remaining = content.saturating_sub(fixed);
        let mut widths: Vec<_> = tracks
            .iter()
            .map(|t| match t {
                Track::Fixed(n) => n.resolve(content).max(1),
                Track::Fraction(n) | Track::Share(n) => (remaining * n / fractions.max(1)).max(1),
                Track::Auto(_) | Track::Content | Track::Fit => 1,
            })
            .collect();
        while widths.iter().sum::<usize>() > content {
            let Some((index, _)) = widths
                .iter()
                .enumerate()
                .filter(|(_, w)| **w > 1)
                .max_by_key(|(_, w)| **w)
            else {
                break;
            };
            widths[index] -= 1;
        }
        // Explicit lines (`grid-column: 2 / -2`) give both the span and the first column.
        let line = |n: i32| -> i64 {
            if n > 0 {
                i64::from(n)
            } else {
                count as i64 + 2 + i64::from(n)
            }
        };
        let (spans, starts): (Vec<usize>, Vec<Option<usize>>) = child_styles
            .iter()
            .enumerate()
            .map(|(index, c)| {
                let start = (c.grid_start != 0).then(|| line(c.grid_start).clamp(1, count as i64));
                let span = if let Some((first, last)) = area_cols[index] {
                    (last - first + 1).clamp(1, count)
                } else if c.grid_start != 0 && c.grid_end != 0 {
                    (line(c.grid_end) - line(c.grid_start)).clamp(1, count as i64) as usize
                } else {
                    c.grid_span.clamp(1, count)
                };
                let start = area_cols[index]
                    .map(|(first, _)| first.min(count - 1))
                    .or(start.map(|s| s as usize - 1));
                (span, start)
            })
            .unzip();
        let places: Vec<Place> = child_styles
            .iter()
            .map(|c| Place {
                halign: None,
                valign: c.align_self.unwrap_or(style.align_items),
            })
            .collect();
        let separator = " ".repeat(gap);
        // Items that span rows (`grid-row: span 2`, or a named area taller than one row) are laid
        // out band by band: rows tied together by a span become one row whose columns stack.
        let row_spans: Vec<usize> = child_styles
            .iter()
            .enumerate()
            .map(|(index, c)| {
                if c.grid_row_start != 0 && c.grid_row_end > c.grid_row_start {
                    (c.grid_row_end - c.grid_row_start) as usize
                } else if c.grid_row_span > 1 {
                    c.grid_row_span.min(children.len())
                } else {
                    area_depth[index]
                }
                .clamp(1, children.len().max(1))
            })
            .collect();
        let wide_dense = style.grid_dense && spans.iter().any(|&n| n > 1);
        if row_lengths.is_none() && (wide_dense || row_spans.iter().any(|&n| n > 1)) {
            let row_starts: Vec<Option<usize>> = child_styles
                .iter()
                .enumerate()
                .map(|(index, c)| {
                    area_rows[index]
                        .or((c.grid_row_start > 0).then(|| c.grid_row_start as usize - 1))
                })
                .collect();
            self.grid_bands(
                Bands {
                    children: &children,
                    spans: &spans,
                    starts: &starts,
                    row_spans: &row_spans,
                    row_starts: &row_starts,
                    widths: &widths,
                    places: &places,
                    dense: style.grid_dense,
                    gap,
                },
                depth,
                style,
            )?;
            for child in positioned {
                self.walk(*child, depth, style)?;
            }
            return Ok(true);
        }
        if let Some(lengths) = row_lengths {
            let mut rest = &children[..];
            let mut rows = Vec::new();
            for length in lengths {
                let (row, tail) = rest.split_at(length);
                rows.push((row, style));
                rest = tail;
            }
            self.columns(
                rows,
                depth,
                widths,
                &separator,
                style.row_gap,
                Cells {
                    places: &places,
                    ..Cells::default()
                },
            )?;
        } else if spans.iter().all(|&n| n == 1)
            && starts.iter().all(Option::is_none)
            && area_rows.iter().all(Option::is_none)
        {
            let rows = children.chunks(count).map(|row| (row, style));
            self.columns(
                rows,
                depth,
                widths,
                &separator,
                style.row_gap,
                Cells {
                    places: &places,
                    ..Cells::default()
                },
            )?;
        } else {
            // Auto-placement with spans: an item that does not fit the rest of the
            // row starts the next one, and a spanning item takes the merged width.
            let mut ranges = Vec::new();
            let (mut start, mut used) = (0, 0);
            for (index, &span) in spans.iter().enumerate() {
                // An item pinned to a column at or before the cursor starts a new row.
                let pinned = starts[index].unwrap_or(used);
                let next_area_row = index > 0 && area_rows[index] != area_rows[index - 1];
                if used > 0 && (pinned < used || pinned + span > count || next_area_row) {
                    ranges.push(start..index);
                    start = index;
                    used = 0;
                }
                used = starts[index].unwrap_or(used) + span;
            }
            ranges.push(start..children.len());
            for (row_index, range) in ranges.into_iter().enumerate() {
                let mut row_widths = Vec::new();
                // Columns before the first pinned item stay empty: indent the row by them.
                let mut column = starts[range.start].unwrap_or(0).min(count - 1);
                let skipped = widths[..column].iter().sum::<usize>() + gap * column;
                for index in range.clone() {
                    let span = spans[index].min(count - column);
                    column = starts[index].unwrap_or(column).min(count - 1);
                    let span = span.min(count - column).max(1);
                    row_widths.push(
                        widths[column..column + span].iter().sum::<usize>() + gap * (span - 1),
                    );
                    column += span;
                }
                let (saved_left, saved_width) = (self.left, self.width);
                self.left += skipped;
                self.width = self.width.saturating_sub(skipped).max(1);
                if row_index > 0 {
                    self.boundary()?;
                    for _ in 0..style.row_gap {
                        self.flush()?;
                    }
                }
                self.columns(
                    std::iter::once((&children[range.clone()], style)),
                    depth,
                    row_widths,
                    &separator,
                    0,
                    Cells {
                        places: &places[range],
                        ..Cells::default()
                    },
                )?;
                self.left = saved_left;
                self.width = saved_width;
            }
        }
        // Keep overlay actions reachable in the terminal without reserving a track.
        for child in positioned {
            self.walk(*child, depth, style)?;
        }
        Ok(true)
    }
}

/// What `Layout::grid_bands` needs to know about a grid whose items span rows.
struct Bands<'a, 'b> {
    children: &'b [ElementRef<'a>],
    spans: &'b [usize],
    starts: &'b [Option<usize>],
    row_spans: &'b [usize],
    row_starts: &'b [Option<usize>],
    widths: &'b [usize],
    places: &'b [Place],
    dense: bool,
    gap: usize,
}

impl Layout {
    /// Auto-places the items on a grid with occupied cells, then draws each band of rows tied
    /// together by a span as one row: a spanning item is one tall cell, and the items beside it
    /// stack in their column. Row heights inside a band are not aligned between columns.
    fn grid_bands(
        &mut self,
        grid: Bands<'_, '_>,
        depth: usize,
        style: &crate::css::Style,
    ) -> Result<()> {
        let count = grid.widths.len();
        let total = grid.children.len();
        let mut occupied: Vec<Vec<bool>> = Vec::new();
        let free =
            |occupied: &Vec<Vec<bool>>, row: usize, column: usize, rows: usize, columns: usize| {
                (row..row + rows).all(|y| {
                    (column..column + columns).all(|x| !occupied.get(y).is_some_and(|line| line[x]))
                })
            };
        // (row, column, rows, columns) per item.
        let mut spots: Vec<(usize, usize, usize, usize)> = Vec::with_capacity(total);
        let (mut cursor_row, mut cursor_column) = (0usize, 0usize);
        for index in 0..total {
            let columns = grid.spans[index].clamp(1, count);
            let rows = grid.row_spans[index];
            let (mut row, mut column) = if grid.dense {
                (0, 0)
            } else {
                (cursor_row, cursor_column)
            };
            if let Some(pinned) = grid.row_starts[index] {
                row = pinned;
                column = 0;
            }
            let pinned_column = grid.starts[index].map(|c| c.min(count - columns));
            let mut guard = 0;
            let spot = loop {
                guard += 1;
                let candidates: Box<dyn Iterator<Item = usize>> = match pinned_column {
                    Some(fixed) => Box::new(std::iter::once(fixed)),
                    None => Box::new(column..=count - columns),
                };
                let found = candidates
                    .into_iter()
                    .find(|&x| free(&occupied, row, x, rows, columns));
                if let Some(x) = found {
                    break (row, x);
                }
                if guard > 4096 || grid.row_starts[index].is_some() && guard > 1 {
                    // A pinned row that is taken: stack below instead of dropping the item.
                    row = occupied.len();
                    column = 0;
                    if guard > 4096 {
                        break (row, pinned_column.unwrap_or(0));
                    }
                    continue;
                }
                row += 1;
                column = 0;
            };
            while occupied.len() < spot.0 + rows {
                occupied.push(vec![false; count]);
            }
            for line in occupied.iter_mut().skip(spot.0).take(rows) {
                for cell in line.iter_mut().skip(spot.1).take(columns) {
                    *cell = true;
                }
            }
            spots.push((spot.0, spot.1, rows, columns));
            cursor_row = spot.0;
            cursor_column = spot.1 + columns;
            if cursor_column >= count {
                cursor_row += 1;
                cursor_column = 0;
            }
        }
        // Bands: runs of rows that no span crosses.
        let mut order: Vec<usize> = (0..total).collect();
        order.sort_by_key(|&i| (spots[i].0, spots[i].1));
        let mut bands: Vec<Vec<usize>> = Vec::new();
        let mut reach = 0;
        for index in order {
            let (row, _, rows, _) = spots[index];
            if bands.is_empty() || row >= reach {
                bands.push(Vec::new());
            }
            bands.last_mut().expect("a band exists").push(index);
            reach = reach.max(row + rows);
        }
        let separator = " ".repeat(grid.gap);
        let span_width = |column: usize, columns: usize| {
            grid.widths[column..column + columns].iter().sum::<usize>() + grid.gap * (columns - 1)
        };
        for (band_index, band) in bands.into_iter().enumerate() {
            // One stack per starting column, items in row order.
            let mut stacks: std::collections::BTreeMap<usize, Vec<usize>> =
                std::collections::BTreeMap::new();
            for &index in &band {
                stacks.entry(spots[index].1).or_default().push(index);
            }
            let reach_of =
                |stack: &Vec<usize>| stack.iter().map(|&i| spots[i].3).max().unwrap_or(1);
            let mut end = 0;
            let overlapping = stacks.iter().any(|(&column, stack)| {
                let clash = column < end;
                end = column + reach_of(stack);
                clash
            });
            let (saved_left, saved_width) = (self.left, self.width);
            if band_index > 0 {
                self.boundary()?;
                for _ in 0..style.row_gap {
                    self.flush()?;
                }
            }
            if overlapping {
                // Column ranges collide (a wide item above two stacks): keep every item, one
                // below the other, at the width of its own columns.
                for index in band {
                    let (_, column, _, columns) = spots[index];
                    let skipped = span_width(0, column) + grid.gap * usize::from(column > 0);
                    self.left = saved_left + skipped;
                    self.width = saved_width.saturating_sub(skipped).max(1);
                    self.columns(
                        std::iter::once((&grid.children[index..=index], style)),
                        depth,
                        vec![span_width(column, columns)],
                        &separator,
                        0,
                        Cells {
                            places: &grid.places[index..=index],
                            ..Cells::default()
                        },
                    )?;
                }
            } else {
                let first = *stacks.keys().next().expect("a band holds an item");
                let skipped = if first == 0 {
                    0
                } else {
                    span_width(0, first) + grid.gap
                };
                let leaders: Vec<ElementRef<'_>> = stacks
                    .values()
                    .map(|stack| grid.children[stack[0]])
                    .collect();
                let extras: Vec<Vec<ElementRef<'_>>> = stacks
                    .values()
                    .map(|stack| stack[1..].iter().map(|&i| grid.children[i]).collect())
                    .collect();
                let places: Vec<Place> =
                    stacks.values().map(|stack| grid.places[stack[0]]).collect();
                let widths: Vec<usize> = stacks
                    .iter()
                    .map(|(&column, stack)| span_width(column, reach_of(stack)))
                    .collect();
                self.left = saved_left + skipped;
                self.width = saved_width.saturating_sub(skipped).max(1);
                self.columns(
                    std::iter::once((&leaders[..], style)),
                    depth,
                    widths,
                    &separator,
                    0,
                    Cells {
                        places: &places,
                        stacked: &extras,
                    },
                )?;
            }
            self.left = saved_left;
            self.width = saved_width;
        }
        Ok(())
    }
}
