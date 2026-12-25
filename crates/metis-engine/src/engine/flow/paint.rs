//! Writes the placed boxes onto a grid of cells and fills in where everything on the page is.
use super::super::{
    Background, Border, ElementBox, Layer, Page, Popup, TextRun, TextStyle, MAX_DOCK_ROWS,
    MAX_LINES,
};
use super::boxes::{Overlay, UNSEEN};
use super::inline::{Anchor, Item, Line};
use super::tree::{Kind, Tree};
use anyhow::{bail, Result};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

struct Span {
    column: usize,
    width: usize,
    text: String,
    style: u16,
}

#[derive(Default)]
struct Canvas(Vec<Vec<Span>>);

impl Canvas {
    /// Whether anything but spaces and rules stands in these cells of a row.
    fn says(&self, row: usize, from: usize, to: usize) -> bool {
        self.0.get(row).is_some_and(|spans| {
            spans.iter().any(|span| {
                span.column < to
                    && from < span.column + span.width
                    && !span.text.trim_matches([' ', '|']).is_empty()
            })
        })
    }

    /// Puts `text` at a cell; it covers whatever was painted there before.
    fn write(&mut self, row: usize, column: usize, text: &str, style: u16) -> Result<()> {
        let width = UnicodeWidthStr::width(text);
        if width == 0 {
            return Ok(());
        }
        if row >= MAX_LINES {
            bail!("Page exceeds line limit");
        }
        if self.0.len() <= row {
            self.0.resize_with(row + 1, Vec::new);
        }
        let spans = &mut self.0[row];
        let end = column + width;
        if spans
            .iter()
            .any(|s| s.column < end && column < s.column + s.width)
        {
            let mut kept = Vec::with_capacity(spans.len() + 2);
            for span in spans.drain(..) {
                if span.column >= end || column >= span.column + span.width {
                    kept.push(span);
                    continue;
                }
                // Keep the whole characters left of and right of the new text.
                let mut at = span.column;
                let (mut head, mut tail, mut tail_at) = (String::new(), String::new(), end);
                for grapheme in span.text.graphemes(true) {
                    let cells = UnicodeWidthStr::width(grapheme);
                    if at + cells <= column {
                        head.push_str(grapheme);
                    } else if at >= end {
                        if tail.is_empty() {
                            tail_at = at;
                        }
                        tail.push_str(grapheme);
                    }
                    at += cells;
                }
                for (column, text) in [(span.column, head), (tail_at, tail)] {
                    if !text.is_empty() {
                        kept.push(Span {
                            column,
                            width: UnicodeWidthStr::width(text.as_str()),
                            text,
                            style: span.style,
                        });
                    }
                }
            }
            *spans = kept;
        }
        spans.push(Span {
            column,
            width,
            text: text.to_owned(),
            style,
        });
        Ok(())
    }

    /// The rows as text with their styled ranges.
    fn finish(mut self, rows: usize, styles: &[TextStyle], page: &mut Page) -> Result<()> {
        self.0.resize_with(rows, Vec::new);
        for (row, mut spans) in self.0.into_iter().enumerate() {
            spans.sort_by_key(|span| span.column);
            let (mut line, mut used) = (String::new(), 0);
            for span in spans {
                line.extend(std::iter::repeat_n(' ', span.column.saturating_sub(used)));
                let start = line.len();
                line.push_str(&span.text);
                used = used.max(span.column) + span.width;
                let Some(style) = styles
                    .get(usize::from(span.style))
                    .filter(|style| **style != TextStyle::default())
                else {
                    continue;
                };
                match page.runs.last_mut() {
                    Some(run) if run.line == row && run.end == start && run.style == *style => {
                        run.end = line.len();
                    }
                    _ => {
                        if page.runs.len() >= 100_000 {
                            bail!("Style complexity limit exceeded");
                        }
                        page.runs.push(TextRun {
                            line: row,
                            start,
                            end: line.len(),
                            style: style.clone(),
                        });
                    }
                }
            }
            let kept = line.trim_end_matches(' ').len();
            // Spaces that only carry a colour are part of the picture.
            if page
                .runs
                .last()
                .is_none_or(|run| run.line != row || run.end <= kept)
            {
                line.truncate(kept);
            }
            page.lines.push(line);
        }
        Ok(())
    }
}

struct Painter<'a> {
    tree: &'a Tree,
    root: usize,
    page: Page,
    canvas: Canvas,
    /// Rows the page needs for everything painted so far.
    rows: usize,
    headings: Vec<(usize, usize)>,
    popup: Option<(usize, usize, usize)>,
    dock: Option<usize>,
    places: Vec<ElementBox>,
}

impl Painter<'_> {
    fn reach(&mut self, row: usize) -> Result<()> {
        if row > MAX_LINES {
            bail!("Page exceeds line limit");
        }
        self.rows = self.rows.max(row);
        Ok(())
    }

    /// `clip` holds the columns that boxes around this one let through.
    fn paint(
        &mut self,
        index: usize,
        x: usize,
        y: usize,
        pinned: &[usize],
        clip: (usize, usize),
    ) -> Result<()> {
        let tree = self.tree;
        let node = &tree.nodes[index];
        let cell = |value: f32| value.round().max(0.0) as usize;
        let x = x + cell(node.layout.location.x);
        let y = y + cell(node.layout.location.y);
        let (width, height) = (cell(node.layout.size.width), cell(node.layout.size.height));
        // The slides of a carousel stand in a row that its box cuts off. Pictures past that
        // edge would cover what is beside it; words there are given a row of their own instead.
        if width > 0 && node.decor.chars == 0 && (x >= clip.1 || x + width <= clip.0) {
            self.pass_over(index, y);
            return Ok(());
        }
        let clip = if node.decor.clips && width > 0 {
            (clip.0.max(x), clip.1.min(x + width))
        } else {
            clip
        };
        if pinned.contains(&index) && height > 0 {
            self.dock = Some(self.dock.map_or(y, |dock| dock.min(y)));
        }
        if let Some(color) = node
            .decor
            .background
            .as_ref()
            .filter(|_| width > 0 && height > 0)
            .filter(|color| !self.has_ground(color, (x, y), (width, height)))
        {
            if self.page.backgrounds.len() >= 10_000 {
                bail!("Background complexity limit exceeded");
            }
            self.reach(y + height)?;
            self.page.backgrounds.push(Background {
                line: y,
                column: x,
                width,
                height,
                color: color.clone(),
            });
        }
        if let Some(sides) = &node.decor.sides {
            let [top, right, bottom, left] = sides.each_ref().map(|side| side.cells());
            // A line down the page has no inside; a frame without one is not drawn.
            let upright = width == 1 && [top, right, bottom, left] == [0, 0, 0, 1];
            if height > 0 && (left + right < width || upright) && top + bottom <= height {
                if self.page.borders.len() >= 10_000 {
                    bail!("Border complexity limit exceeded");
                }
                self.reach(y + height)?;
                let mut sides = (**sides).clone();
                for side in &mut sides {
                    side.width = side.cells();
                }
                self.page.borders.push(Border {
                    line: y,
                    column: x,
                    width,
                    height,
                    sides,
                });
            }
        }
        if node.decor.main {
            self.page.main = Some(y);
        }
        if node.decor.heading {
            self.headings.push((y, y + height.max(1)));
        }
        if node.decor.popup && width > 0 && height > 0 {
            self.popup = Some((y, x, width));
        }
        if let Kind::Inline(inline) = &node.kind {
            for line in &inline.lines {
                self.line(&inline.items, line, x, y + line.y)?;
            }
        }
        for &child in &node.children {
            self.paint(child, x, y, pinned, clip)?;
        }
        if node.decor.divided {
            self.divide(index, x, y, width)?;
        }
        Ok(())
    }

    /// Whether the box lies on one of its own colour. Boxes take their colour from what holds
    /// them, and one that can be seen through would grow darker with each.
    fn has_ground(&self, color: &str, (x, y): (usize, usize), size: (usize, usize)) -> bool {
        const NEAREST: usize = 64;
        let (right, bottom) = (x + size.0, y + size.1);
        let below = self.page.backgrounds.iter().rev().take(NEAREST).find(|b| {
            b.column < right && x < b.column + b.width && b.line < bottom && y < b.line + b.height
        });
        below.is_some_and(|b| {
            b.color == color
                && b.column <= x
                && b.line <= y
                && b.column + b.width >= right
                && b.line + b.height >= bottom
        })
    }

    /// Keeps the links and pictures of a box that is not drawn where the box would be: they can
    /// still be listed and opened.
    fn pass_over(&mut self, index: usize, y: usize) {
        let tree = self.tree;
        let node = &tree.nodes[index];
        if let Kind::Inline(inline) = &node.kind {
            for &link in inline.lines.iter().flat_map(|line| &line.links) {
                if let Some(link) = self.page.links.get_mut(link) {
                    link.line = y;
                }
            }
            for item in &inline.items {
                let (image, videos) = match item {
                    Item::Picture(picture) => (picture.image, picture.videos.clone()),
                    Item::Anchor(Anchor::Image(image)) => (Some(*image), 0..0),
                    Item::Anchor(Anchor::Video(video)) => (None, *video..*video + 1),
                    _ => continue,
                };
                for video in videos {
                    if let Some(video) = self.page.videos.get_mut(video) {
                        video.line = y;
                    }
                }
                if let Some(image) = image.and_then(|image| self.page.images.get_mut(image)) {
                    image.line = y;
                }
            }
        }
        for &child in &node.children {
            self.pass_over(child, y);
        }
    }

    /// Rules the columns of a painted table on every row that says something.
    fn divide(&mut self, table: usize, x: usize, y: usize, width: usize) -> Result<()> {
        let tree = self.tree;
        for &cell in &tree.nodes[table].children {
            let layout = tree.nodes[cell].layout;
            let column = layout.location.x.round().max(0.0) as usize;
            if column < 2 {
                continue;
            }
            let top = y + layout.location.y.round().max(0.0) as usize;
            for row in top..top + layout.size.height.round().max(0.0) as usize {
                if self.canvas.says(row, x, x + width) {
                    self.canvas.write(row, x + column - 2, "|", 0)?;
                }
            }
        }
        Ok(())
    }

    /// Where a box of the page is, in cells.
    fn place(&self, index: usize, target: usize, x: usize, y: usize) -> Option<(usize, usize)> {
        let node = &self.tree.nodes[index];
        let x = x + node.layout.location.x.max(0.0) as usize;
        let y = y + node.layout.location.y.max(0.0) as usize;
        if index == target {
            return Some((x, y));
        }
        node.children
            .iter()
            .find_map(|&child| self.place(child, target, x, y))
    }

    /// Draws a menu over what was painted where it was opened.
    fn overlay(&mut self, overlay: &Overlay, page_width: usize) -> Result<()> {
        let Some(&panel) = self.tree.nodes[overlay.root].children.first() else {
            return Ok(());
        };
        let layout = self.tree.nodes[panel].layout;
        let (width, height) = (
            layout.size.width.max(0.0) as usize,
            layout.size.height.max(0.0) as usize,
        );
        let (x, line) = self
            .place(self.root, overlay.anchor, 0, 0)
            .unwrap_or_default();
        let most = page_width.saturating_sub(width);
        let (x, line) = match overlay.spot {
            // Never further down than the page itself.
            Some((x, row)) => {
                let rows = self.tree.nodes[self.root].layout.size.height.max(0.0) as usize;
                (x, row.min(rows))
            }
            None => (x, line),
        };
        let right = overlay.right && overlay.spot.is_none();
        let column = if right { most } else { x.min(most) };
        if width == 0 || height == 0 || self.page.layers.len() >= 64 {
            return Ok(());
        }
        self.reach(line + height)?;
        self.page.layers.push(Layer {
            line,
            column,
            width,
            height,
            backgrounds: self.page.backgrounds.len(),
            borders: self.page.borders.len(),
            images: self.page.images.len(),
        });
        for row in line..line + height {
            self.canvas.write(row, column, &" ".repeat(width), 0)?;
        }
        self.locate(overlay.root, column, line);
        self.paint(overlay.root, column, line, &[], (0, usize::MAX))
    }

    /// Notes where the elements of a box and of those in it are, drawn or not.
    fn locate(&mut self, index: usize, x: usize, y: usize) {
        let tree = self.tree;
        let node = &tree.nodes[index];
        let cell = |value: f32| value.round().max(0.0) as usize;
        let x = x + cell(node.layout.location.x);
        let y = y + cell(node.layout.location.y);
        let place = |node: u32, x: usize, y: usize, width: usize, height: usize| {
            let small = |value: usize| value.min(MAX_LINES) as u32;
            ElementBox {
                node,
                x: small(x),
                y: small(y),
                width: small(width),
                height: small(height),
            }
        };
        let (width, height) = (cell(node.layout.size.width), cell(node.layout.size.height));
        self.places
            .extend(node.owners.iter().map(|&of| place(of, x, y, width, height)));
        if let Kind::Inline(inline) = &node.kind {
            if !inline.marks.is_empty() {
                // Left, top, right and bottom edge of every item.
                let mut items = vec![None::<[usize; 4]>; inline.items.len()];
                let join = |to: &mut Option<[usize; 4]>, [l, t, r, b]: [usize; 4]| {
                    *to = Some(match *to {
                        Some(at) => [at[0].min(l), at[1].min(t), at[2].max(r), at[3].max(b)],
                        None => [l, t, r, b],
                    });
                };
                for line in &inline.lines {
                    let texts = line
                        .pieces
                        .iter()
                        .map(|&(item, at, wide)| (item, at, wide, 1));
                    for (item, at, wide, high) in texts.chain(line.boxes.iter().copied()) {
                        if let Some(edges) = items.get_mut(item) {
                            join(edges, [at, line.y, at + wide, line.y + high]);
                        }
                    }
                }
                for (of, range) in &inline.marks {
                    let mut edges = None;
                    for item in items.get(range.clone()).into_iter().flatten().flatten() {
                        join(&mut edges, *item);
                    }
                    if let Some([l, t, r, b]) = edges {
                        self.places.push(place(*of, x + l, y + t, r - l, b - t));
                    }
                }
            }
        }
        for &child in &node.children {
            self.locate(child, x, y);
        }
    }

    fn line(&mut self, items: &[Item], line: &Line, x: usize, row: usize) -> Result<()> {
        self.reach(row + line.height)?;
        for fragment in &line.fragments {
            if fragment.style != UNSEEN {
                self.canvas
                    .write(row, x + fragment.column, &fragment.text, fragment.style)?;
            }
        }
        for &link in &line.links {
            if let Some(link) = self.page.links.get_mut(link) {
                link.line = row;
            }
        }
        for &anchor in &line.anchors {
            match anchor {
                Anchor::Image(index) => {
                    if let Some(image) = self.page.images.get_mut(index) {
                        image.line = row;
                    }
                }
                Anchor::Video(index) => {
                    if let Some(video) = self.page.videos.get_mut(index) {
                        video.line = row;
                    }
                }
                Anchor::Heading => self.headings.push((row, row + 1)),
            }
        }
        for &(item, column, width, height) in &line.boxes {
            let Some(Item::Picture(picture)) = items.get(item) else {
                continue;
            };
            let (column, width, height) = (x + column, width.min(240), height.min(64));
            self.reach(row + height)?;
            let player = !picture.videos.is_empty();
            for index in picture.videos.clone() {
                if let Some(video) = self.page.videos.get_mut(index) {
                    (video.line, video.column) = (row, column);
                    (video.width, video.height) = (width, height);
                }
            }
            if let Some(image) = picture
                .image
                .and_then(|index| self.page.images.get_mut(index))
            {
                (image.line, image.column, image.width) = (row, column, width);
                // The controls of a player have its last row.
                image.height = if player {
                    height.saturating_sub(1).max(1)
                } else {
                    height
                };
            }
            if picture.style != UNSEEN {
                let mut label = String::new();
                for grapheme in picture.label.graphemes(true) {
                    if UnicodeWidthStr::width(label.as_str()) + UnicodeWidthStr::width(grapheme)
                        > width
                    {
                        break;
                    }
                    if !grapheme.chars().any(char::is_control) {
                        label.push_str(grapheme);
                    }
                }
                self.canvas.write(row, column, &label, picture.style)?;
            }
        }
        Ok(())
    }
}

/// Paints the tree under `root` into `page`.
pub(super) fn paint(
    tree: &Tree,
    root: usize,
    pinned: &[usize],
    overlays: &[Overlay],
    styles: &[TextStyle],
    page: Page,
) -> Result<Page> {
    let mut painter = Painter {
        tree,
        root,
        page,
        canvas: Canvas::default(),
        rows: 0,
        headings: Vec::new(),
        popup: None,
        dock: None,
        places: Vec::new(),
    };
    painter.locate(root, 0, 0);
    painter.paint(root, 0, 0, pinned, (0, usize::MAX))?;
    let width = tree.nodes[root].layout.size.width.max(0.0) as usize;
    for overlay in overlays {
        painter.overlay(overlay, width)?;
    }
    let Painter {
        mut page,
        canvas,
        mut rows,
        headings,
        popup,
        dock,
        places,
        ..
    } = painter;
    page.places = places;
    // A link or a picture needs a row to stand on.
    if !page.links.is_empty() || !page.images.is_empty() || !page.videos.is_empty() {
        rows = rows.max(1);
    }
    canvas.finish(rows, styles, &mut page)?;
    for (from, to) in headings {
        let found =
            (from..to.min(page.lines.len())).find(|&row| !page.lines[row].trim().is_empty());
        page.headings.extend(found);
    }
    page.headings.sort_unstable();
    page.headings.dedup();
    page.main = page.main.filter(|&row| row < page.lines.len());
    page.dock = dock.filter(|&start| start < rows && rows - start <= MAX_DOCK_ROWS);
    let end = page.dock.unwrap_or(rows);
    page.popup = popup
        .filter(|&(line, ..)| line < end)
        .map(|(line, column, width)| Popup {
            line,
            height: end - line,
            column,
            width: width.clamp(1, 240),
        });
    Ok(page)
}
