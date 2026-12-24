//! A piece of layout made on its own, in its own coordinates, and then put on the page:
//! a cell of a row, a float beside the text, a menu over it.
use super::*;

#[derive(Default)]
pub(super) struct Fragment {
    pub(super) lines: Vec<String>,
    /// The cells it covers, which may be more than its text needs.
    pub(super) width: usize,
    headings: Vec<usize>,
    pub(super) runs: Vec<TextRun>,
    /// Entries already in the page's lists, with their rows inside the fragment.
    links: Vec<(usize, usize)>,
    pub(super) images: Vec<(usize, usize)>,
    videos: Vec<(usize, usize)>,
    pub(super) backgrounds: Vec<Background>,
    pub(super) borders: Vec<Border>,
    overlays: Vec<Overlay>,
}
/// A fragment that lies over the page wherever its anchor ends up.
pub(super) struct Overlay {
    line: usize,
    column: isize,
    fragment: Fragment,
}
/// A box at one side that the lines beside it make room for.
pub(super) struct Float {
    line: usize,
    column: usize,
    right_side: bool,
    /// A picture inside a line: only the text of the same block goes beside it.
    inline: bool,
    fragment: Fragment,
}
impl Float {
    fn bottom(&self) -> usize {
        self.line + self.fragment.lines.len()
    }
}
/// Columns of text that must remain beside a float.
const BESIDE: usize = 24;
/// The same for a small picture in a line of text.
const BESIDE_PICTURE: usize = 10;
const MAX_FLOATS: usize = 256;
const MAX_OVERLAYS: usize = 8;
const MAX_OVERLAY_ROWS: usize = 40;

impl Fragment {
    pub(super) fn shift_down(&mut self, rows: usize) {
        if rows == 0 {
            return;
        }
        self.lines
            .splice(0..0, std::iter::repeat_n(String::new(), rows));
        for line in &mut self.headings {
            *line += rows;
        }
        for run in &mut self.runs {
            run.line += rows;
        }
        for paint in &mut self.backgrounds {
            paint.line += rows;
        }
        for border in &mut self.borders {
            border.line += rows;
        }
        for overlay in &mut self.overlays {
            overlay.line += rows;
        }
        for entry in self
            .links
            .iter_mut()
            .chain(&mut self.images)
            .chain(&mut self.videos)
        {
            entry.1 += rows;
        }
    }
    /// Nothing to see and nothing to activate.
    fn is_empty(&self) -> bool {
        self.links.is_empty()
            && self.images.is_empty()
            && self.videos.is_empty()
            && self.borders.is_empty()
            && self.overlays.is_empty()
            && self.lines.iter().all(|line| line.trim().is_empty())
    }
}

/// `line` with the cells from `column` on replaced by `patch`, `width` cells wide. Style runs
/// are byte ranges, so the ones of both are moved along.
fn compose(
    line: &str,
    runs: &[TextRun],
    patch: &str,
    patch_runs: impl Iterator<Item = TextRun>,
    column: usize,
    width: usize,
) -> (String, Vec<TextRun>) {
    let (mut cells, mut head, mut tail, mut tail_cell) = (0, line.len(), line.len(), None);
    for (at, grapheme) in line.grapheme_indices(true) {
        let next = cells + UnicodeWidthStr::width(grapheme);
        if next > column && head == line.len() && tail_cell.is_none() && at < head {
            head = at;
        }
        if cells >= column + width {
            tail = at;
            tail_cell = Some(cells);
            break;
        }
        cells = next;
    }
    let mut text = line[..head].to_owned();
    let used = UnicodeWidthStr::width(text.as_str());
    text.extend(std::iter::repeat_n(' ', column.saturating_sub(used)));
    let offset = text.len();
    text.push_str(patch);
    let mut out: Vec<TextRun> = runs
        .iter()
        .filter(|run| run.start < head)
        .map(|run| TextRun {
            end: run.end.min(head),
            ..run.clone()
        })
        .collect();
    out.extend(patch_runs.map(|run| TextRun {
        start: run.start + offset,
        end: run.end + offset,
        ..run
    }));
    if let Some(start) = tail_cell {
        let used = UnicodeWidthStr::width(text.as_str());
        text.extend(std::iter::repeat_n(' ', start.saturating_sub(used)));
        let moved = text.len();
        text.push_str(&line[tail..]);
        out.extend(runs.iter().filter(|run| run.end > tail).map(|run| TextRun {
            start: run.start.max(tail) - tail + moved,
            end: run.end - tail + moved,
            ..run.clone()
        }));
    } else if patch.is_empty() {
        text.truncate(text.trim_end().len().max(head));
    }
    (text, out)
}

impl Layout {
    /// Lay something out by itself in `width` cells. The line being built is left as it was.
    pub(super) fn capture(
        &mut self,
        width: usize,
        body: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<Fragment> {
        let line = std::mem::take(&mut self.line);
        let floats = std::mem::take(&mut self.floats);
        let saved = (
            self.cells,
            self.space,
            self.left,
            self.width,
            self.painting,
            self.style.clone(),
            self.align,
        );
        let base = self.page.lines.len();
        let first = (
            self.page.headings.len(),
            self.page.runs.len(),
            self.page.links.len(),
            self.page.images.len(),
            self.page.videos.len(),
        );
        let first_background = self.page.backgrounds.len();
        let first_border = self.page.borders.len();
        let first_overlay = self.overlays.len();
        (self.cells, self.space, self.left, self.width) = (0, false, 0, width);
        self.nested += 1;
        let result = body(self).and_then(|()| self.finish_floats());
        self.nested -= 1;
        result?;
        let rows = |lines: Vec<usize>| lines.into_iter().map(|line| line - base).collect();
        let mut fragment = Fragment {
            headings: rows(self.page.headings.split_off(first.0)),
            runs: self.page.runs.split_off(first.1),
            links: (first.2..self.page.links.len())
                .map(|i| (i, self.page.links[i].line.saturating_sub(base)))
                .collect(),
            images: (first.3..self.page.images.len())
                .map(|i| (i, self.page.images[i].line.saturating_sub(base)))
                .collect(),
            videos: (first.4..self.page.videos.len())
                .map(|i| (i, self.page.videos[i].line.saturating_sub(base)))
                .collect(),
            backgrounds: self.page.backgrounds.split_off(first_background),
            borders: self.page.borders.split_off(first_border),
            overlays: self.overlays.split_off(first_overlay),
            lines: self.page.lines.split_off(base),
            width: 0,
        };
        for run in &mut fragment.runs {
            run.line -= base;
        }
        for paint in &mut fragment.backgrounds {
            paint.line -= base;
        }
        for border in &mut fragment.borders {
            border.line -= base;
        }
        for overlay in &mut fragment.overlays {
            overlay.line = overlay.line.saturating_sub(base);
        }
        if fragment.lines.is_empty() {
            fragment.lines.push(String::new());
        }
        let last = fragment.lines.len() - 1;
        for entry in fragment
            .links
            .iter_mut()
            .chain(&mut fragment.images)
            .chain(&mut fragment.videos)
        {
            entry.1 = entry.1.min(last);
        }
        let boxes = fragment
            .images
            .iter()
            .map(|&(i, _)| self.page.images[i].column + self.page.images[i].width)
            .chain(
                fragment
                    .videos
                    .iter()
                    .map(|&(i, _)| self.page.videos[i].column + self.page.videos[i].width),
            );
        fragment.width = fragment
            .lines
            .iter()
            .map(|line| UnicodeWidthStr::width(line.as_str()))
            .chain(boxes)
            .max()
            .unwrap_or(0);
        self.line = line;
        self.floats = floats;
        (
            self.cells,
            self.space,
            self.left,
            self.width,
            self.painting,
            self.style,
            self.align,
        ) = saved;
        Ok(fragment)
    }
    /// Drop blank rows below everything the fragment shows.
    fn trim_end(&self, fragment: &mut Fragment) {
        let used = (fragment.borders.iter().map(|b| b.line + b.height))
            .chain(fragment.backgrounds.iter().map(|b| b.line + b.height))
            .chain(fragment.links.iter().map(|entry| entry.1 + 1))
            .chain(
                (fragment.images.iter()).map(|&(i, line)| line + self.page.images[i].height.max(1)),
            )
            .chain(
                (fragment.videos.iter()).map(|&(i, line)| line + self.page.videos[i].height.max(1)),
            )
            .max()
            .unwrap_or(0)
            .max(1);
        while fragment.lines.len() > used
            && fragment
                .lines
                .last()
                .is_some_and(|line| line.trim().is_empty())
        {
            fragment.lines.pop();
        }
    }
    /// Everything but the text and its style: where the fragment's boxes and links are now.
    pub(super) fn place(&mut self, fragment: &mut Fragment, row: usize, column: usize) {
        self.page
            .headings
            .extend(fragment.headings.iter().map(|line| row + line));
        for &(index, line) in &fragment.links {
            self.page.links[index].line = row + line;
        }
        for &(index, line) in &fragment.images {
            let image = &mut self.page.images[index];
            image.line = row + line;
            image.column += column;
        }
        for &(index, line) in &fragment.videos {
            let video = &mut self.page.videos[index];
            video.line = row + line;
            video.column += column;
        }
        for mut paint in fragment.backgrounds.drain(..) {
            paint.line += row;
            paint.column += column;
            self.page.backgrounds.push(paint);
        }
        for mut border in fragment.borders.drain(..) {
            border.line += row;
            border.column += column;
            self.page.borders.push(border);
        }
        for mut overlay in fragment.overlays.drain(..) {
            overlay.line += row;
            overlay.column += column as isize;
            self.overlays.push(overlay);
        }
    }
    /// Put a fragment over finished lines, adding rows where it reaches past them.
    pub(super) fn stamp(
        &mut self,
        mut fragment: Fragment,
        row: usize,
        column: usize,
    ) -> Result<()> {
        let height = fragment.lines.len();
        while self.page.lines.len() < row + height {
            if self.page.lines.len() >= MAX_LINES {
                bail!("Page exceeds line limit");
            }
            self.page.lines.push(String::new());
        }
        let runs = &mut self.page.runs;
        let after = runs.split_off(runs.partition_point(|run| run.line < row + height));
        let old = runs.split_off(runs.partition_point(|run| run.line < row));
        let mut old = &old[..];
        let mut own = &fragment.runs[..];
        for (y, patch) in fragment.lines.iter().enumerate() {
            let line = row + y;
            let (here, rest) = old.split_at(old.partition_point(|run| run.line <= line));
            old = rest;
            let (patch_runs, rest) = own.split_at(own.partition_point(|run| run.line <= y));
            own = rest;
            let patch_runs = patch_runs.iter().map(|run| TextRun {
                line,
                ..run.clone()
            });
            let (text, merged) = compose(
                &self.page.lines[line],
                here,
                patch,
                patch_runs,
                column,
                fragment.width,
            );
            self.page.lines[line] = text;
            runs.extend(merged);
        }
        runs.extend(after);
        if runs.len() > 100_000 {
            bail!("Style complexity limit exceeded");
        }
        self.place(&mut fragment, row, column);
        Ok(())
    }

    /// The first and the last-but-one cell that text may use on the row being built.
    pub(super) fn line_left(&self) -> usize {
        self.left_at(self.page.lines.len())
    }
    pub(super) fn line_right(&self) -> usize {
        self.right_at(self.page.lines.len())
    }
    fn left_at(&self, row: usize) -> usize {
        self.floats
            .iter()
            .filter(|f| !f.right_side && (f.line..f.bottom()).contains(&row))
            .map(|f| f.column + f.fragment.width + 1)
            .fold(self.left, usize::max)
    }
    fn right_at(&self, row: usize) -> usize {
        self.floats
            .iter()
            .filter(|f| f.right_side && (f.line..f.bottom()).contains(&row))
            .map(|f| f.column.saturating_sub(1))
            .fold(self.width, usize::min)
    }
    /// End the floats of this piece of layout: from here on it is ordinary rows.
    pub(super) fn finish_floats(&mut self) -> Result<()> {
        self.boundary()?;
        for float in std::mem::take(&mut self.floats) {
            self.stamp(float.fragment, float.line, float.column)?;
        }
        Ok(())
    }
    /// Continue below the floats that `below` selects.
    pub(super) fn clear_floats(&mut self, below: impl Fn(usize, &Float) -> bool) -> Result<()> {
        let bottom = self
            .floats
            .iter()
            .enumerate()
            .filter(|(index, float)| below(*index, float))
            .map(|(_, float)| float.bottom())
            .max()
            .unwrap_or(0);
        if self.page.lines.len() < bottom {
            self.boundary()?;
            while self.page.lines.len() < bottom {
                self.flush()?;
            }
        }
        Ok(())
    }
    pub(super) fn clear_sides(&mut self, sides: u8) -> Result<()> {
        self.clear_floats(|_, float| sides & if float.right_side { 2 } else { 1 } != 0)
    }
    /// At the end of a block: pictures in its lines, and with `all` every float it started.
    pub(super) fn clear_own(&mut self, first: usize, all: bool) -> Result<()> {
        self.clear_floats(|index, float| index >= first && (all || float.inline))
    }
    /// Room for a box that does not let floats into itself. It goes below them when they
    /// leave too little.
    pub(super) fn room_beside_floats(&mut self) -> Result<(usize, usize)> {
        let (left, right) = (self.line_left(), self.line_right());
        if right.saturating_sub(left) >= BESIDE.min(self.width.saturating_sub(self.left)) {
            return Ok((left, right));
        }
        self.clear_floats(|_, _| true)?;
        Ok((self.left, self.width))
    }
    /// Start a row whose floats leave no room for words below them.
    pub(super) fn skip_narrow_rows(&mut self) -> Result<()> {
        while self.line_right().saturating_sub(self.line_left()) < 6
            && self
                .floats
                .iter()
                .any(|float| float.bottom() > self.page.lines.len())
        {
            self.flush()?;
        }
        Ok(())
    }
    fn add_float(
        &mut self,
        mut fragment: Fragment,
        mut row: usize,
        right_side: bool,
        inline: bool,
    ) -> Result<()> {
        self.trim_end(&mut fragment);
        let (left, right) = (self.left_at(row), self.right_at(row));
        // Text already on this row stays: the box starts beside it, or on the next one.
        if row == self.page.lines.len()
            && self.cells > 0
            && !(right_side && self.cells + 1 + fragment.width <= right)
        {
            row += 1;
        }
        self.floats.push(Float {
            line: row,
            column: if right_side {
                right.saturating_sub(fragment.width)
            } else {
                left
            },
            right_side,
            inline,
            fragment,
        });
        Ok(())
    }
    /// The outer width of a floated box; `None` when it holds nothing.
    fn float_width(
        &self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
        inherited: &crate::css::Style,
        depth: usize,
    ) -> Option<usize> {
        let mut budget = 2000;
        let (min, max, _) = self.intrinsic(element, inherited, depth, &mut budget);
        if max == 0 {
            return None;
        }
        let whole = self.width.saturating_sub(self.left);
        let edges = if style.border_box {
            0
        } else {
            style.padding[1]
                + style.padding[3]
                + style.borders[1].cells()
                + style.borders[3].cells()
        } + style.margin[1]
            + style.margin[3];
        let mut width = match style.width.filter(|w| w.resolve(whole) > 0) {
            Some(length) => (length.resolve(whole) + edges).max(min.min(WORD_FLOOR)),
            None => max,
        };
        if let Some(limit) = style.max_width {
            width = width.min(limit.resolve(whole) + edges);
        }
        Some(width)
    }
    /// Whether text goes on beside a run of floats. Otherwise they are the columns of a row.
    #[inline(never)]
    pub(super) fn floats_beside_text(
        &self,
        run: &[(ElementRef<'_>, crate::css::Style)],
        next: Option<&(ElementRef<'_>, crate::css::Style)>,
        inherited: &crate::css::Style,
        depth: usize,
    ) -> bool {
        let text = next.is_some_and(|(element, style)| {
            style.clear == 0 && !crate::html_tree::text(*element).trim().is_empty()
        });
        if !text || run.iter().any(|(_, style)| style.float_side == 0) {
            return false;
        }
        let whole = self.width.saturating_sub(self.left);
        let widths = run
            .iter()
            .filter_map(|(element, style)| self.float_width(*element, style, inherited, depth))
            .collect::<Vec<_>>();
        run[1..].iter().any(|(_, style)| style.clear != 0)
            || widths.iter().map(|width| width + 1).sum::<usize>() + BESIDE <= whole
            || widths.windows(2).all(|pair| pair[0] + pair[1] > whole)
    }
    /// `float: left | right`: the box goes to its side and what follows flows beside it.
    /// False when there is no room for both; the box is then an ordinary one.
    #[inline(never)]
    pub(super) fn float(
        &mut self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
        inherited: &crate::css::Style,
        depth: usize,
    ) -> Result<bool> {
        if self.floats.len() >= MAX_FLOATS {
            return Ok(false);
        }
        let whole = self.width.saturating_sub(self.left);
        let Some(width) = self.float_width(element, style, inherited, depth) else {
            return Ok(false);
        };
        if width + 1 + BESIDE > whole {
            return Ok(false);
        }
        // Never above an earlier float, nor beside one it clears. Where the earlier ones leave no
        // room, below the first that ends. The text goes on where it is.
        let blocks = |float: &&Float| style.clear & if float.right_side { 2 } else { 1 } != 0;
        let mut row = (self.floats.iter().map(|float| float.line))
            .chain(self.floats.iter().filter(blocks).map(Float::bottom))
            .fold(self.page.lines.len(), usize::max);
        while width + 1 + BESIDE > self.right_at(row).saturating_sub(self.left_at(row)) {
            let ends = self.floats.iter().map(Float::bottom);
            let Some(bottom) = ends.filter(|&bottom| bottom > row).min() else {
                return Ok(false);
            };
            row = bottom;
        }
        self.anchored = Some(element.id());
        let mut fragment = self.capture(width, |layout| {
            // Its width is decided here; a percentage must not apply twice.
            layout.fill_items.push(element.id());
            let walked = layout.walk(*element, depth, inherited);
            layout.fill_items.pop();
            walked
        })?;
        if fragment.is_empty() {
            return Ok(true);
        }
        fragment.width = fragment
            .width
            .max(if style.width.is_some() { width } else { 0 })
            .max(
                fragment
                    .borders
                    .iter()
                    .map(|b| b.column + b.width)
                    .chain(fragment.backgrounds.iter().map(|b| b.column + b.width))
                    .max()
                    .unwrap_or(0),
            );
        self.add_float(fragment, row, style.float_side == 2, false)?;
        Ok(true)
    }

    /// A menu, tooltip or small dialog that a page opened over its content.
    fn pops_over(&self, element: ElementRef<'_>, style: &crate::css::Style) -> bool {
        let popped = element.value().attr("data-metis-popover").is_some();
        self.live
            && !self.page.reader
            && style.positioned_outside_flow
            && (!style.fixed || popped)
            && !style.invisible
            && self.overlays.len() < MAX_OVERLAYS
            && (popped
                || matches!(
                    element.value().attr("role"),
                    Some("menu" | "listbox" | "tooltip" | "dialog")
                )
                || style.z_index >= 10
                    && style.has_top
                    && !style.has_bottom
                    && element
                        .descendants()
                        .filter_map(ElementRef::wrap)
                        .filter(|e| matches!(e.value().name(), "a" | "button"))
                        .nth(1)
                        .is_some())
            && !crate::html_tree::text(element).trim().is_empty()
    }
    #[inline(never)]
    pub(super) fn popover(
        &mut self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
        inherited: &crate::css::Style,
        depth: usize,
    ) -> Result<bool> {
        if !self.pops_over(element, style) {
            return Ok(false);
        }
        let mut budget = 2000;
        let (_, max, _) = self.intrinsic(element, inherited, depth, &mut budget);
        let limit = self.page_width.saturating_sub(4);
        let first = self.page.links.len();
        let visited = self.visited;
        let fragment = self.panel(element, inherited, depth, max.clamp(8, limit.clamp(8, 60)))?;
        // A tall or wide one is a part of the page that happens to be positioned.
        if fragment.lines.len() > MAX_OVERLAY_ROWS {
            self.forget(&fragment, first);
            self.visited = visited;
            return Ok(false);
        }
        if fragment.lines.iter().all(|line| line.trim().is_empty()) {
            return Ok(true);
        }
        let column = if style.has_right && !style.has_left {
            self.width as isize - fragment.width as isize
        } else {
            self.left as isize
        };
        self.overlays.push(Overlay {
            line: self.page.lines.len() + usize::from(self.cells > 0),
            column,
            fragment,
        });
        Ok(true)
    }
    /// Undo what a captured fragment left in the page's own lists.
    fn forget(&mut self, fragment: &Fragment, first_link: usize) {
        let forms = self.page.links[first_link..]
            .iter()
            .filter(|link| link.form.is_some())
            .count();
        self.page.forms.truncate(self.page.forms.len() - forms);
        let controls = self.page.links[first_link..]
            .iter()
            .filter(|link| {
                self.page
                    .controls
                    .iter()
                    .any(|field| link.click_only && field.node_id == link.node_id)
            })
            .count();
        self.page
            .controls
            .truncate(self.page.controls.len() - controls);
        self.page.links.truncate(first_link);
        if let Some(&(index, _)) = fragment.images.first() {
            self.page.images.truncate(index);
        }
        if let Some(&(index, _)) = fragment.videos.first() {
            self.page.videos.truncate(index);
        }
    }
    /// An opaque box with a frame, whatever the element draws for itself.
    pub(super) fn panel(
        &mut self,
        element: ElementRef<'_>,
        inherited: &crate::css::Style,
        depth: usize,
        width: usize,
    ) -> Result<Fragment> {
        self.anchored = Some(element.id());
        let mut fragment = self.capture(width, |layout| {
            layout.fill_items.push(element.id());
            let walked = layout.walk(*element, depth, inherited);
            layout.fill_items.pop();
            walked
        })?;
        self.trim_end(&mut fragment);
        let framed = fragment.borders.iter().any(|b| {
            b.line == 0
                && b.height == fragment.lines.len()
                && b.column == 0
                && b.sides.iter().all(|side| side.cells() > 0)
        });
        let wide = fragment
            .borders
            .iter()
            .map(|b| b.column + b.width)
            .max()
            .unwrap_or(0);
        fragment.width = fragment.width.max(wide);
        if framed {
            return Ok(fragment);
        }
        // One column of padding and the frame itself.
        fragment.shift_down(1);
        fragment.lines.push(String::new());
        for line in &mut fragment.lines {
            line.insert_str(0, "  ");
        }
        for run in &mut fragment.runs {
            run.start += 2;
            run.end += 2;
        }
        for paint in &mut fragment.backgrounds {
            paint.column += 2;
        }
        for border in &mut fragment.borders {
            border.column += 2;
        }
        for &(index, _) in &fragment.images {
            self.page.images[index].column += 2;
        }
        for &(index, _) in &fragment.videos {
            self.page.videos[index].column += 2;
        }
        for overlay in &mut fragment.overlays {
            overlay.column += 2;
        }
        fragment.width += 4;
        let side = crate::css::BorderSide {
            width: 1,
            style: crate::css::BorderStyle::Solid,
            color: Some("#808080".into()),
        };
        fragment.borders.insert(
            0,
            Border {
                line: 0,
                column: 0,
                width: fragment.width,
                height: fragment.lines.len(),
                sides: std::array::from_fn(|_| side.clone()),
            },
        );
        Ok(fragment)
    }
    /// Draw the menus that were opened over the page, after everything they cover.
    pub(super) fn finish_overlays(&mut self) -> Result<()> {
        self.boundary()?;
        let mut waiting = std::mem::take(&mut self.overlays);
        let mut left = 4 * MAX_OVERLAYS;
        while !waiting.is_empty() && left > 0 {
            left -= 1;
            let mut overlay = waiting.remove(0);
            let fragment = &mut overlay.fragment;
            let width = fragment.width;
            let most = self.page_width.saturating_sub(fragment.width) as isize;
            let column = overlay.column.clamp(0, most) as usize;
            self.page.layers.push(Layer {
                line: overlay.line,
                column,
                width: fragment.width,
                height: fragment.lines.len(),
                backgrounds: self.page.backgrounds.len(),
                borders: self.page.borders.len(),
                images: self.page.images.len(),
            });
            for line in &mut fragment.lines {
                let used = UnicodeWidthStr::width(line.as_str());
                line.extend(std::iter::repeat_n(' ', width.saturating_sub(used)));
            }
            self.stamp(overlay.fragment, overlay.line, column)?;
            waiting.append(&mut self.overlays);
        }
        Ok(())
    }

    /// The columns and rows a picture gets, or `None` to print its description instead.
    /// `room` is unknown while a row is still being measured.
    pub(super) fn picture_box(
        &self,
        source: &str,
        style: &crate::css::Style,
        room: Option<usize>,
    ) -> Option<(usize, usize)> {
        picture_cells(
            self.pictures.as_deref()?,
            source,
            style,
            room,
            self.page_width,
        )
    }
    /// Whether only the file can tell how large a picture is.
    pub(super) fn unmeasured(&self, source: &str, style: &crate::css::Style) -> bool {
        self.pictures
            .as_deref()
            .is_some_and(|known| unmeasured(known, source, style))
    }
    /// Reserve the cells of a picture. Its description stands there until it is drawn.
    #[inline(never)]
    pub(super) fn picture(
        &mut self,
        source: &str,
        label: &str,
        style: &crate::css::Style,
    ) -> Result<Option<(usize, usize, usize, usize)>> {
        let room = |layout: &Self| layout.line_right().saturating_sub(layout.line_left());
        if self
            .picture_box(source, style, Some(room(self).max(2)))
            .is_none()
        {
            return Ok(None);
        }
        if !self.line.is_empty() && !self.marker_only_line() {
            self.boundary()?;
        }
        let marker = UnicodeWidthStr::width(self.line.trim());
        let whole = self.width.saturating_sub(self.left).max(2);
        let (columns, _) = self
            .picture_box(source, style, Some(whole.saturating_sub(marker).max(2)))
            .unwrap_or((2, 1));
        if columns + marker > room(self) {
            // It fits a row of its own but not beside the picture before it.
            let line = (
                std::mem::take(&mut self.line),
                std::mem::take(&mut self.cells),
            );
            let from = self.page.lines.len();
            while self.page.runs.last().is_some_and(|run| run.line == from) {
                self.page.runs.pop();
            }
            self.clear_floats(|_, _| true)?;
            let moved = self.page.lines.len();
            for token in line.0.split_whitespace() {
                let number = token.trim_matches(|c: char| !c.is_ascii_digit());
                if let Some(link) = number
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| self.page.links.get_mut(n.checked_sub(1)?))
                {
                    link.line = moved;
                }
            }
            (self.line, self.cells) = line;
        }
        let (columns, rows) = self
            .picture_box(
                source,
                style,
                Some(room(self).saturating_sub(marker).max(2)),
            )
            .unwrap_or((2, 1));
        let row = self.page.lines.len();
        while self.page.runs.last().is_some_and(|run| run.line == row) {
            self.page.runs.pop();
        }
        let mut text = std::mem::take(&mut self.line).trim().to_owned();
        (self.cells, self.space) = (0, false);
        let mut used = 0;
        for grapheme in label.graphemes(true) {
            let width = UnicodeWidthStr::width(grapheme);
            if used + width > columns {
                break;
            }
            text.push_str(if grapheme.chars().any(char::is_control) {
                " "
            } else {
                grapheme
            });
            used += width;
        }
        if self.painting && used > 0 {
            self.visible_glyphs += used;
        }
        // Even without a description the action has something to show.
        self.visible_glyphs += usize::from(self.painting);
        let mut lines = vec![String::new(); rows];
        lines[0] = text;
        let beside = room(self).saturating_sub(marker + columns + 1) >= BESIDE_PICTURE;
        let spare = room(self).saturating_sub(marker + columns);
        let indent = match self.align {
            0 => 0,
            1 => spare / 2,
            _ => spare,
        };
        let beside = beside && indent == 0;
        let column = self.line_left() + indent + marker;
        let fragment = Fragment {
            lines,
            width: marker + columns,
            ..Fragment::default()
        };
        if self.floats.len() >= MAX_FLOATS {
            self.clear_floats(|_, _| true)?;
            self.finish_floats()?;
        }
        let line_left = self.line_left() + indent;
        self.floats.push(Float {
            line: row,
            column: line_left,
            right_side: false,
            inline: true,
            fragment,
        });
        let index = self.floats.len() - 1;
        if !beside {
            self.clear_floats(|at, _| at == index)?;
        }
        Ok(Some((row, column, columns, rows)))
    }
    /// The width of a picture that is a block of its own, for `margin: auto`.
    #[inline(never)]
    pub(super) fn picture_width(
        &self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
        room: usize,
    ) -> Option<usize> {
        let el = element.value();
        let source = safe_text(el.attr("src").or_else(|| el.attr("poster"))?);
        let source = source.replace(['\n', '\t'], "");
        self.picture_box(&source, style, Some(room))
            .map(|(columns, _)| columns)
    }
}

/// The columns and rows of a picture, from what the page declares and the file says. `room` is
/// the width of the line it stands in, `page` the terminal's.
pub(super) fn picture_cells(
    pictures: &Pictures,
    source: &str,
    style: &crate::css::Style,
    room: Option<usize>,
    page: usize,
) -> Option<(usize, usize)> {
    const MOST_ROWS: f32 = 20.0;
    /// Sides from this many tenths of pixels on get rows enough to be recognised.
    const SMALL: f32 = 2.4;
    let natural = match pictures.get(source) {
        Some((0, _) | (_, 0)) => return None,
        Some(&(w, h)) => Some((w as f32 / 10.0, h as f32 / 10.0)),
        None => None,
    };
    let size = &style.picture;
    let resolve = |length: crate::css::Length| match length {
        crate::css::Length::Cells(n) => Some(n as f32),
        other => room.map(|room| other.resolve(room) as f32),
    };
    let wide = size.width.flatten().and_then(resolve).filter(|n| *n > 0.0);
    let high = size.height.flatten().and_then(|length| match length {
        crate::css::Length::Cells(n) if n > 0 => Some(n as f32),
        _ => None,
    });
    // The file itself knows best once it is here; until then what the page declares.
    let ratio = natural.map(|(w, h)| w / h).or(size.ratio);
    let (mut width, mut height) = match (wide, high, ratio, natural) {
        (Some(w), Some(h), Some(r), _) => (w.min(h * r), h.min(w / r)),
        (Some(w), Some(h), None, _) => (w, h),
        (Some(w), None, Some(r), _) => (w, w / r),
        (None, Some(h), Some(r), _) => (h * r, h),
        (None, None, _, Some(natural)) => natural,
        _ => return None,
    };
    let room = room.unwrap_or(page) as f32;
    let limit = |value: Option<f32>, now: f32| value.map_or(1.0, |max| (max / now).min(1.0));
    let scale = limit(
        style.max_width.and_then(resolve).filter(|n| *n > 0.0),
        width,
    )
    .min(limit(
        size.max_height.and_then(resolve).filter(|n| *n > 0.0),
        height,
    ));
    (width, height) = (width * scale, height * scale);
    if height < SMALL || width < 2.0 {
        return None;
    }
    // A cell is twice as tall as it is wide.
    let mut rows = height / 2.0;
    if rows < 3.0 {
        (width, rows) = (width * 3.0 / rows, 3.0);
    }
    let shrink = (room / width).min(MOST_ROWS / rows).min(1.0);
    let (columns, rows) = (width * shrink, rows * shrink);
    (columns >= 2.0 && room >= 2.0)
        .then(|| (columns.round() as usize, (rows.round() as usize).max(1)))
}

/// Nothing says how large the picture is: the box waits for the file.
pub(super) fn unmeasured(known: &Pictures, source: &str, style: &crate::css::Style) -> bool {
    // A share of a box says nothing about the other side.
    let given = |side: Option<Option<crate::css::Length>>| {
        matches!(side.flatten(), Some(crate::css::Length::Cells(_)))
    };
    let (wide, high) = (given(style.picture.width), given(style.picture.height));
    !known.contains_key(source)
        && !(wide && high)
        && !((wide || high) && style.picture.ratio.is_some())
}

/// The address of an image: its own, or the one a lazy loader will put there later.
pub(super) fn picture_source(element: ElementRef<'_>) -> Option<std::borrow::Cow<'_, str>> {
    let fits = |source: &&str| !source.trim().is_empty() && source.len() <= 131_072;
    let el = element.value();
    let own = el.attr("src").filter(fits);
    // A tiny inline picture only holds the place until the script swaps it.
    let real = own.filter(|source| !(source.starts_with("data:") && source.len() < 2_000));
    if let Some(source) = real {
        return Some(source.into());
    }
    let listed = ["data-src", "data-lazy-src", "data-original"]
        .iter()
        .find_map(|name| el.attr(name).filter(fits))
        .or_else(|| {
            el.attr("srcset")
                .or_else(|| el.attr("data-srcset"))
                .and_then(from_set)
        })
        .or_else(|| {
            element
                .parent()
                .and_then(ElementRef::wrap)
                .filter(|parent| parent.value().name() == "picture")?
                .children()
                .filter_map(ElementRef::wrap)
                .filter(|child| {
                    child.value().name() == "source"
                        && !matches!(
                            child.value().attr("type"),
                            Some("image/avif" | "image/svg+xml" | "image/jxl")
                        )
                })
                .find_map(|child| {
                    (child.value().attr("srcset"))
                        .or_else(|| child.value().attr("data-srcset"))
                        .and_then(from_set)
                })
        });
    listed.or(own).filter(fits).map(Into::into)
}
/// The smallest candidate of a `srcset` that is wide enough for a terminal.
fn from_set(set: &str) -> Option<&str> {
    let mut best: Option<(&str, f32)> = None;
    for part in set.split(", ").flat_map(|part| part.split(",\n")).take(32) {
        let mut words = part.trim().trim_end_matches(',').split_whitespace();
        let Some(address) = words.next() else {
            continue;
        };
        let size = match words.next() {
            Some(size) if size.ends_with('w') => size.trim_end_matches('w').parse().unwrap_or(0.0),
            Some(size) => size.trim_end_matches('x').parse::<f32>().unwrap_or(1.0) * 480.0,
            None => 480.0,
        };
        let better = best.is_none_or(|(_, old)| {
            if old < 480.0 {
                size > old
            } else {
                (480.0..old).contains(&size)
            }
        });
        if better {
            best = Some((address, size));
        }
    }
    best.map(|(address, _)| address)
}
