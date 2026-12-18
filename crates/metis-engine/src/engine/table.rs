use super::*;

/// What a row of `Layout::columns` holds besides its first items.
#[derive(Default)]
pub(super) struct Cells<'x, 'a> {
    /// Alignment of each cell, in drawing order across all rows.
    pub(super) places: &'x [Place],
    /// More items stacked below the first one of a cell, by column; only for a single row.
    pub(super) stacked: &'x [Vec<ElementRef<'a>>],
}

impl Layout {
    pub(super) fn table(
        &mut self,
        node: NodeRef<'_, Node>,
        parent: &crate::css::Style,
        depth: usize,
    ) -> Result<bool> {
        let element = ElementRef::wrap(node).expect("table element");
        let selector = Selector::parse("tr").expect("selector");
        let rows: Vec<_> = element
            .select(&selector)
            .filter(|row| crate::html_tree::active(*row))
            .filter(|row| {
                row.ancestors()
                    .filter_map(ElementRef::wrap)
                    .find(|e| e.value().name() == "table")
                    .is_some_and(|t| t.id() == node.id())
            })
            .take(1025)
            .filter_map(|row| {
                let group = row
                    .parent()
                    .and_then(ElementRef::wrap)
                    .filter(|group| matches!(group.value().name(), "thead" | "tbody" | "tfoot"));
                let inherited = group.map(|group| self.element_style(group, parent));
                if inherited.as_ref().is_some_and(|style| style.hidden) {
                    return None;
                }
                let style = self.element_style(row, inherited.as_ref().unwrap_or(parent));
                if style.hidden {
                    return None;
                }
                let cells: Vec<_> = row
                    .children()
                    .filter_map(ElementRef::wrap)
                    .filter(|e| matches!(e.value().name(), "td" | "th"))
                    .filter(|cell| !self.element_style(*cell, &style).hidden)
                    .collect();
                (!cells.is_empty()).then_some((cells, style))
            })
            .collect();
        if rows.is_empty() || rows.len() > 1024 {
            return Ok(false);
        }
        // A spacer cell with `colspan` is empty by construction; it can stand in as
        // that many empty columns. Spanning real content is not representable.
        let empty = |cell: &ElementRef<'_>| {
            crate::html_tree::text(*cell).trim().is_empty()
                && !cell.descendants().filter_map(ElementRef::wrap).any(|e| {
                    matches!(
                        e.value().name(),
                        "a" | "img" | "input" | "button" | "select" | "textarea" | "video"
                    )
                })
        };
        let span = |cell: &ElementRef<'_>| {
            cell.value()
                .attr("colspan")
                .and_then(|v| v.trim().parse::<usize>().ok())
                .filter(|n| (2..=16).contains(n))
        };
        if rows.iter().flat_map(|(cells, _)| cells).any(|e| {
            e.value().attr("rowspan").is_some_and(|v| v != "1")
                || e.value()
                    .attr("colspan")
                    .is_some_and(|v| v != "1" && !(span(e).is_some() && empty(e)))
        }) {
            return Ok(false);
        }
        let rows: Vec<_> = rows
            .into_iter()
            .map(|(cells, style)| {
                let cells: Vec<_> = cells
                    .into_iter()
                    .flat_map(|cell| {
                        let repeat = span(&cell).filter(|_| empty(&cell)).unwrap_or(1);
                        std::iter::repeat_n(cell, repeat)
                    })
                    .collect();
                (cells, style)
            })
            .collect();
        let columns = rows.iter().map(|(cells, _)| cells.len()).max().unwrap_or(0);
        if columns == 0 || columns > 16 {
            return Ok(false);
        }
        let left = self.left;
        let limit = self.width;
        let presentation = element.value().attr("role") == Some("presentation")
            || element.value().attr("border") == Some("0")
            || (element.value().attr("cellspacing") == Some("0")
                && element.value().attr("cellpadding") == Some("0")
                && element
                    .select(&Selector::parse("input,select,textarea").expect("selector"))
                    .find(|control| crate::html_tree::active(*control))
                    .is_some());
        let separator = if presentation { "  " } else { " | " };
        let available = limit
            .saturating_sub(left + separator.len() * (columns - 1))
            .max(columns * 3);
        let mut widths = vec![3usize; columns];
        // Unclamped content width per column, to hand out spare room afterwards,
        // and the narrowest an image placeholder can be drawn.
        let mut ideal = vec![3usize; columns];
        let mut image_min = vec![0usize; columns];
        let actions = Selector::parse("a[href],button[data-metis-node-id]:not([disabled])")
            .expect("selector");
        let mut action_number = self.page.links.len();
        for (row, _) in &rows {
            for (col, cell) in row.iter().enumerate() {
                let text = crate::html_tree::text(*cell);
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let width = unicode_width::UnicodeWidthStr::width(text.as_str());
                let mut marker_width = 0usize;
                for action in cell
                    .select(&actions)
                    .filter(|action| crate::html_tree::active(*action))
                {
                    if action
                        .value()
                        .attr("href")
                        .is_some_and(|href| href.len() > 8192)
                    {
                        continue;
                    }
                    action_number += 1;
                    marker_width += action_number.ilog10() as usize + 3;
                }
                widths[col] = widths[col].max((width + marker_width).clamp(3, 40));
                ideal[col] = ideal[col].max(width + marker_width);
                // Replaced controls/images contribute intrinsic width even
                // though their DOM text is empty (notably search forms).
                for control in cell
                    .select(
                        &Selector::parse("input:not([type=hidden]),textarea,select,img")
                            .expect("selector"),
                    )
                    .filter(|control| crate::html_tree::active(*control))
                {
                    let preferred = if control.value().name() == "img" {
                        control
                            .value()
                            .attr("alt")
                            .map_or(8, UnicodeWidthStr::width)
                    } else {
                        24
                    };
                    widths[col] = widths[col].max(preferred.clamp(3, 40));
                    if control.value().name() == "img" {
                        image_min[col] = image_min[col].max(preferred.clamp(3, 8));
                    }
                }
            }
        }
        // A table whose columns cannot fit the container it sits in (a centred
        // 600px column) spreads left and right up to the terminal instead of
        // chopping every word to three cells.
        let (mut left, mut limit, mut available) = (left, limit, available);
        let need: usize = ideal.iter().map(|w| (*w).min(40)).sum();
        if self.nested == 0 && need > available && (left > 0 || limit < self.page_width) {
            let wanted = need.min(
                self.page_width
                    .saturating_sub(separator.len() * (columns - 1)),
            );
            limit = self.page_width;
            left = left.min(limit.saturating_sub(wanted + separator.len() * (columns - 1)));
            available = limit
                .saturating_sub(left + separator.len() * (columns - 1))
                .max(columns * 3);
        }
        let saved = (self.left, self.width);
        self.left = left;
        self.width = limit;
        let requested: Vec<_> = (0..columns)
            .map(|col| {
                rows.iter()
                    .find_map(|(row, style)| self.element_style(*row.get(col)?, style).width)
            })
            .collect();
        if requested.iter().any(Option::is_some) {
            let fixed: usize = requested
                .iter()
                .flatten()
                .map(|w| w.resolve(available))
                .sum();
            let flexible = requested.iter().filter(|w| w.is_none()).count();
            for (col, request) in requested.iter().enumerate() {
                widths[col] = request
                    .map(|w| w.resolve(available))
                    .unwrap_or_else(|| available.saturating_sub(fixed) / flexible.max(1))
                    .max(3);
            }
        }
        if requested.iter().all(Option::is_none) {
            // Columns capped at 40 cells would leave a wide terminal mostly empty
            // beside a long title column: share the spare room among the columns
            // whose text still wants more.
            let mut spare = available.saturating_sub(widths.iter().sum::<usize>());
            while spare > 0 {
                let wanting: Vec<usize> = (0..columns).filter(|&c| widths[c] < ideal[c]).collect();
                if wanting.is_empty() {
                    break;
                }
                let share = (spare / wanting.len()).max(1);
                for col in wanting {
                    let give = share.min(ideal[col] - widths[col]).min(spare);
                    widths[col] += give;
                    spare -= give;
                    if spare == 0 {
                        break;
                    }
                }
            }
        }
        for (width, minimum) in widths.iter_mut().zip(&image_min) {
            *width = (*width).max(*minimum);
        }
        while widths.iter().sum::<usize>() > available {
            let Some((index, _)) = widths
                .iter()
                .enumerate()
                .filter(|(c, w)| **w > 3 && **w > image_min[*c])
                .max_by_key(|(_, w)| **w)
            else {
                break;
            };
            widths[index] -= 1;
        }
        let result = self.columns(
            rows.iter().map(|(cells, style)| (cells.as_slice(), style)),
            depth,
            widths,
            separator,
            0,
            Cells::default(),
        );
        (self.left, self.width) = saved;
        result?;
        Ok(true)
    }
    pub(super) fn columns<'a, 'b, 'c>(
        &mut self,
        rows: impl IntoIterator<Item = (&'b [ElementRef<'a>], &'c crate::css::Style)>,
        depth: usize,
        mut widths: Vec<usize>,
        separator: &str,
        row_gap: usize,
        extra: Cells<'_, 'a>,
    ) -> Result<()>
    where
        'a: 'b,
    {
        struct Cell {
            valign: crate::css::Align,
            lines: Vec<String>,
            headings: Vec<usize>,
            runs: Vec<TextRun>,
            links: Vec<(usize, usize)>,
            images: Vec<(usize, usize)>,
            videos: Vec<(usize, usize)>,
            backgrounds: Vec<Background>,
            borders: Vec<Border>,
            align: u8,
        }
        self.boundary()?;
        let table_base = self.page.lines.len();
        let left = self.left;
        let limit = self.width;
        let mut rendered = Vec::new();
        let mut ordinal = 0;
        for (row, parent) in rows {
            let mut cells = Vec::new();
            for (column, cell) in row.iter().enumerate() {
                let place = extra.places.get(ordinal).copied().unwrap_or_default();
                ordinal += 1;
                let first_heading = self.page.headings.len();
                let first_run = self.page.runs.len();
                let first_link = self.page.links.len();
                let first_image = self.page.images.len();
                let first_video = self.page.videos.len();
                let first_background = self.page.backgrounds.len();
                let first_border = self.page.borders.len();
                self.left = 0;
                self.width = widths[column];
                self.nested += 1;
                let walked = self.walk(**cell, depth, parent);
                self.nested -= 1;
                walked?;
                for more in extra.stacked.get(column).into_iter().flatten() {
                    self.boundary()?;
                    self.nested += 1;
                    let walked = self.walk(**more, depth, parent);
                    self.nested -= 1;
                    walked?;
                }
                self.boundary()?;
                let mut headings = self.page.headings.split_off(first_heading);
                for row in &mut headings {
                    *row -= table_base;
                }
                let mut lines = self.page.lines.split_off(table_base);
                if lines.is_empty() {
                    lines.push(String::new());
                }
                let mut runs = self.page.runs.split_off(first_run);
                for run in &mut runs {
                    run.line -= table_base;
                }
                let mut backgrounds = self.page.backgrounds.split_off(first_background);
                for paint in &mut backgrounds {
                    paint.line -= table_base;
                }
                let mut borders = self.page.borders.split_off(first_border);
                for border in &mut borders {
                    border.line -= table_base;
                }
                let links = (first_link..self.page.links.len())
                    .map(|i| (i, self.page.links[i].line.saturating_sub(table_base)))
                    .collect();
                let images = (first_image..self.page.images.len())
                    .map(|i| (i, self.page.images[i].line.saturating_sub(table_base)))
                    .collect();
                let videos = (first_video..self.page.videos.len())
                    .map(|i| (i, self.page.videos[i].line.saturating_sub(table_base)))
                    .collect();
                for line in &lines {
                    widths[column] =
                        widths[column].max(unicode_width::UnicodeWidthStr::width(line.as_str()));
                }
                let align = place.halign.unwrap_or(match cell.value().attr("align") {
                    Some("center") => 1,
                    Some("right") => 2,
                    _ => 0,
                });
                cells.push(Cell {
                    valign: place.valign,
                    lines,
                    headings,
                    runs,
                    links,
                    images,
                    videos,
                    backgrounds,
                    borders,
                    align,
                });
            }
            rendered.push(cells);
        }
        self.left = left;
        self.width = limit;
        self.style = TextStyle::default();
        for mut row in rendered {
            let base =
                self.page.lines.len() + usize::from(self.page.lines.len() > table_base) * row_gap;
            let height = row.iter().map(|c| c.lines.len()).max().unwrap_or(1);
            // `align-items`/`align-self`: shorter items sit at the centre or end of
            // the row. The default stretch (and start) keeps every cell on top.
            for cell in &mut row {
                let spare = height - cell.lines.len();
                let shift = match cell.valign {
                    crate::css::Align::Center => spare / 2,
                    crate::css::Align::End => spare,
                    _ => 0,
                };
                if shift == 0 {
                    continue;
                }
                cell.lines
                    .splice(0..0, std::iter::repeat_n(String::new(), shift));
                for line in &mut cell.headings {
                    *line += shift;
                }
                for run in &mut cell.runs {
                    run.line += shift;
                }
                for paint in &mut cell.backgrounds {
                    paint.line += shift;
                }
                for border in &mut cell.borders {
                    border.line += shift;
                }
                for entry in cell
                    .links
                    .iter_mut()
                    .chain(&mut cell.images)
                    .chain(&mut cell.videos)
                {
                    entry.1 += shift;
                }
            }
            for cell in &row {
                self.page
                    .headings
                    .extend(cell.headings.iter().map(|line| base + line));
                for &(index, relative) in &cell.links {
                    self.page.links[index].line = base + relative;
                }
                for &(index, relative) in &cell.videos {
                    self.page.videos[index].line = base + relative;
                }
                for &(index, relative) in &cell.images {
                    self.page.images[index].line = base + relative;
                }
            }
            if base > table_base {
                for _ in 0..row_gap {
                    self.flush()?;
                }
            }
            let base = self.page.lines.len();
            let mut column = left;
            for (index, cell) in row.iter().enumerate() {
                for paint in &cell.backgrounds {
                    let mut paint = paint.clone();
                    paint.line += base;
                    paint.column += column;
                    self.page.backgrounds.push(paint);
                }
                for border in &cell.borders {
                    let mut border = border.clone();
                    border.line += base;
                    border.column += column;
                    self.page.borders.push(border);
                }
                column += widths[index] + UnicodeWidthStr::width(separator);
            }
            for y in 0..height {
                if self.page.lines.len() >= MAX_LINES {
                    bail!("Table line limit exceeded");
                }
                // A cell's block height or padding can leave a whole line empty.
                // Keep its spacing and paint coordinates, but only draw column
                // separators alongside content. Preserve byte offsets for runs.
                let spacer = separator == " | "
                    && row
                        .iter()
                        .all(|cell| cell.lines.get(y).is_none_or(|text| text.trim().is_empty()));
                let mut line = " ".repeat(left);
                for (col, cell) in row.iter().enumerate() {
                    if col > 0 {
                        line.push_str(if spacer { "   " } else { separator });
                    }
                    let text = cell.lines.get(y).map(String::as_str).unwrap_or("");
                    let width = UnicodeWidthStr::width(text);
                    let alignment_width = cell
                        .borders
                        .iter()
                        .map(|border| border.column + border.width)
                        .max()
                        .unwrap_or(widths[col])
                        .min(widths[col]);
                    let leading = match cell.align {
                        1 => alignment_width.saturating_sub(width) / 2,
                        2 => alignment_width.saturating_sub(width),
                        _ => 0,
                    };
                    line.extend(std::iter::repeat_n(' ', leading));
                    let offset = line.len();
                    line.push_str(text);
                    for run in cell.runs.iter().filter(|run| run.line == y) {
                        let mut run = run.clone();
                        run.line = base + y;
                        run.start += offset;
                        run.end += offset;
                        self.page.runs.push(run);
                    }
                    if col + 1 < row.len() {
                        line.extend(std::iter::repeat_n(
                            ' ',
                            widths[col].saturating_sub(width + leading),
                        ));
                    }
                }
                self.page.lines.push(line);
            }
        }
        Ok(())
    }
}
