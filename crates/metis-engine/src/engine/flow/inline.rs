//! A run of text, markers and pictures, broken into the lines of its box.
use super::super::fragment::picture_cells;
use super::super::postprocess::KEPT_ROW;
use super::super::{break_pieces, has_break_point, Pictures, WORD_FLOOR};
use super::tree::{Kind, Tree};
use crate::css::{Length, PictureSize, WhiteSpace};
use taffy::{AvailableSpace, BlockContext, Clear, LayoutInput, LayoutOutput, RunMode, Size};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(super) enum Item {
    /// Text of one paint style; its spaces count as `space` says.
    Text {
        text: String,
        style: u16,
        space: WhiteSpace,
    },
    /// The gap margins or padding make between two neighbours.
    Space,
    /// `<br>`
    Break,
    /// `[3]` or a list bullet: it stays with the word after it.
    Marker {
        text: String,
        style: u16,
        link: Option<usize>,
        space_after: bool,
    },
    /// A picture or a player: a box of cells inside the line.
    Picture(Box<Picture>),
    /// Something the page lists that stands here without cells of its own.
    Anchor(Anchor),
}

#[derive(Clone, Copy)]
pub(super) enum Anchor {
    Image(usize),
    Video(usize),
    /// A heading that is part of a line of text.
    Heading,
}

pub(super) struct Picture {
    pub(super) source: String,
    pub(super) size: PictureSize,
    pub(super) max_width: Option<Length>,
    /// Shown in the box until the picture is drawn.
    pub(super) label: String,
    pub(super) style: u16,
    /// Entry of `Page::images` that gets the box; a player's last row holds its controls.
    pub(super) image: Option<usize>,
    pub(super) videos: std::ops::Range<usize>,
}

pub(super) struct Inline {
    pub(super) items: Vec<Item>,
    /// `text-align`: 0 start, 1 centre, 2 end.
    pub(super) align: u8,
    /// All its words ask to stay on one line.
    pub(super) nowrap: bool,
    /// Its lines of code are broken at the box's edge: something stands right of it.
    pub(super) fold: bool,
    pub(super) lines: Vec<Line>,
    /// Cells its widest word needs, without the number of a link before it.
    pub(super) solid: usize,
    pub(super) pictures: Option<std::rc::Rc<Pictures>>,
    /// Elements inside the text: their number in the document and the items they hold.
    pub(super) marks: Vec<(u32, std::ops::Range<usize>)>,
}

pub(super) struct Fragment {
    pub(super) column: usize,
    pub(super) text: String,
    pub(super) style: u16,
}

#[derive(Default)]
pub(super) struct Line {
    pub(super) y: usize,
    pub(super) height: usize,
    pub(super) fragments: Vec<Fragment>,
    /// Link entries whose marker stands on this line.
    pub(super) links: Vec<usize>,
    /// Item index, column, width and height of the pictures on this line.
    pub(super) boxes: Vec<(usize, usize, usize, usize)>,
    /// Item index, column and width of the text on this line.
    pub(super) pieces: Vec<(usize, usize, usize)>,
    /// Images and videos listed on this line that take no box.
    pub(super) anchors: Vec<Anchor>,
}

/// Where text may go on one row, in cells from the box's left edge.
pub(super) type Room<'a> = dyn FnMut(usize) -> (usize, usize, usize) + 'a;

/// What is waiting to be placed as one unbreakable unit.
#[derive(Default)]
struct Word {
    /// Text, its style and the item it is from.
    parts: Vec<(String, u16, usize)>,
    width: usize,
    links: Vec<usize>,
    boxed: Option<(usize, usize, usize)>,
    anchors: Vec<Anchor>,
}

impl Word {
    fn is_empty(&self) -> bool {
        self.parts.is_empty()
            && self.links.is_empty()
            && self.anchors.is_empty()
            && self.boxed.is_none()
    }
    fn add(&mut self, text: &str, style: u16, item: usize) {
        self.width += UnicodeWidthStr::width(text);
        match self.parts.last_mut() {
            Some((last, of, from)) if *of == style && *from == item => last.push_str(text),
            _ => self.parts.push((text.to_owned(), style, item)),
        }
    }
}

struct Breaker<'a, 'r> {
    lines: Vec<Line>,
    line: Line,
    /// Cells used of the current line, from its left edge.
    used: usize,
    left: usize,
    right: usize,
    space: Option<u16>,
    word: Word,
    /// The item being read.
    item: usize,
    /// A marker was just written: the next space belongs to the same unit.
    glued: bool,
    room: &'a mut Room<'r>,
    longest: usize,
    /// The same without the link numbers before a word, which may stand on the row above it.
    solid: usize,
    /// Cells the rows after a list marker are indented by, to stand under its text.
    hang: usize,
    /// What `hang` is outside a line of code.
    margin: usize,
    /// No text yet on the current line of code: its indentation is still open.
    fresh: bool,
    /// Lines that ask not to wrap are broken all the same.
    fold: bool,
}

impl Breaker<'_, '_> {
    fn open(&mut self) {
        // A row the floats leave no room on is passed over.
        let (row, left, right) = (self.room)(self.line.y);
        self.line.y = row;
        let hang = if self.lines.is_empty() { 0 } else { self.hang };
        self.left = left + hang.min(right.saturating_sub(left) / 2);
        self.right = right.max(left + 1);
    }
    fn newline(&mut self) {
        let mut done = std::mem::take(&mut self.line);
        done.height = done.height.max(1);
        self.line.y = done.y + done.height;
        self.lines.push(done);
        self.used = 0;
        self.space = None;
        self.open();
    }
    fn break_line(&mut self) {
        self.place();
        self.end_row();
    }
    /// Ends a line of the source, not one that was only too long.
    fn end_row(&mut self) {
        self.hang = self.margin;
        self.fresh = true;
        self.newline();
    }
    fn fits(&self, width: usize) -> bool {
        self.left + self.used + usize::from(self.space.is_some() && self.used > 0) + width
            <= self.right
    }
    /// Writes text at the cursor of the current line.
    fn write(&mut self, text: &str, style: u16, item: usize) {
        let column = self.left + self.used;
        let width = UnicodeWidthStr::width(text);
        self.used += width;
        match self.line.pieces.last_mut() {
            Some((of, from, cells)) if *of == item && *from + *cells == column => *cells += width,
            _ => self.line.pieces.push((item, column, width)),
        }
        match self.line.fragments.last_mut() {
            Some(last)
                if last.style == style
                    && last.column + UnicodeWidthStr::width(last.text.as_str()) == column =>
            {
                last.text.push_str(text);
            }
            _ => self.line.fragments.push(Fragment {
                column,
                text: text.to_owned(),
                style,
            }),
        }
    }
    fn gap(&mut self) {
        if let Some(style) = self.space.take() {
            if self.used > 0 {
                self.write(" ", style, self.item);
            }
        }
    }
    /// Puts the waiting word on a line, cutting it where it is wider than the box.
    fn place(&mut self) {
        self.glued = false;
        let word = std::mem::take(&mut self.word);
        if word.is_empty() {
            return;
        }
        // Entries that draw nothing take no space of their own.
        if word.parts.is_empty() && word.boxed.is_none() {
            self.line.links.extend(&word.links);
            self.line.anchors.extend(&word.anchors);
            return;
        }
        let width = word.width + word.boxed.map_or(0, |(_, width, _)| width);
        self.longest = self.longest.max(width.min(WORD_FLOOR));
        let text: String = word.parts.iter().map(|(text, ..)| text.as_str()).collect();
        let mut bare = text.as_str();
        while let Some((number, after)) =
            bare.strip_prefix('[').and_then(|rest| rest.split_once(']'))
        {
            if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
                break;
            }
            bare = after.trim_start();
        }
        self.solid = self.solid.max(UnicodeWidthStr::width(bare));
        if self.used > 0 && !self.fits(width) {
            self.newline();
        }
        self.gap();
        self.line.links.extend(&word.links);
        self.line.anchors.extend(&word.anchors);
        for (text, style, item) in &word.parts {
            if self.left + self.used + UnicodeWidthStr::width(text.as_str()) <= self.right {
                self.write(text, *style, *item);
            } else {
                self.cut(text, *style, *item);
            }
        }
        if let Some((item, width, height)) = word.boxed {
            if self.used > 0 && self.left + self.used + width > self.right {
                self.newline();
            }
            self.line
                .boxes
                .push((item, self.left + self.used, width, height));
            self.line.height = self.line.height.max(height);
            self.used += width;
        }
    }
    /// A token wider than what is left breaks after `/ - _ .`, and inside a piece only when the
    /// piece alone is wider than the box.
    fn cut(&mut self, text: &str, style: u16, item: usize) {
        let pieces = if has_break_point(text) {
            break_pieces(text)
        } else {
            vec![text]
        };
        // A number is never split: what follows it goes on the next row instead.
        let pieces = pieces.into_iter().flat_map(|piece| {
            let mut rest = piece;
            std::iter::from_fn(move || {
                let end = rest
                    .strip_prefix('[')
                    .and_then(|after| after.find(']'))
                    .map(|end| end + 2)
                    .filter(|&end| rest[1..end - 1].bytes().all(|b| b.is_ascii_digit()))
                    .unwrap_or(rest.len());
                let (piece, after) = rest.split_at(end);
                rest = after;
                (!piece.is_empty()).then_some(piece)
            })
        });
        for mut piece in pieces {
            let mut width = UnicodeWidthStr::width(piece);
            if self.used > 0 && self.left + self.used + width > self.right {
                self.newline();
                // The space that kept it from a number stays behind with the number.
                piece = piece.trim_start_matches(' ');
                width = UnicodeWidthStr::width(piece);
            }
            if self.left + width <= self.right {
                self.write(piece, style, item);
                continue;
            }
            for grapheme in piece.graphemes(true) {
                let width = UnicodeWidthStr::width(grapheme);
                if self.used > 0 && self.left + self.used + width > self.right {
                    self.newline();
                }
                self.write(grapheme, style, item);
            }
        }
    }
    fn normal(&mut self, text: &str, style: u16, keep_lines: bool) {
        let mut start = 0;
        for (at, c) in text.char_indices() {
            if !matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                continue;
            }
            self.piece(&text[start..at], style);
            start = at + c.len_utf8();
            if keep_lines && c == '\n' {
                self.break_line();
            } else if !self.glued {
                self.place();
                self.space = Some(style);
            } else if self
                .word
                .parts
                .last()
                .is_some_and(|(last, ..)| !last.ends_with(' '))
            {
                self.word.add(" ", style, self.item);
            }
        }
        self.piece(&text[start..], style);
    }
    fn piece(&mut self, piece: &str, style: u16) {
        if piece.is_empty() {
            return;
        }
        self.glued = false;
        if piece.chars().any(char::is_control) {
            let clean: String = piece.chars().filter(|c| !c.is_control()).collect();
            self.word.add(&clean, style, self.item);
        } else {
            self.word.add(piece, style, self.item);
        }
    }
    /// Text whose spaces and line breaks are kept.
    fn preserved(&mut self, text: &str, style: u16, wraps: bool) {
        self.place();
        let bends = wraps || self.fold;
        // A space before this text is one of its neighbour's, and stays between them.
        if self.left + self.used < self.right || !wraps {
            self.gap();
        }
        self.space = None;
        for (index, row) in text.split('\n').enumerate() {
            if index > 0 {
                // An empty row between others is part of the text, not spacing to be closed up.
                // The next element may still write on this one, so it is told only at its end.
                if self.used == 0 && self.line.boxes.is_empty() && !self.lines.is_empty() {
                    self.write(&KEPT_ROW.to_string(), style, self.item);
                }
                self.end_row();
            }
            let row = row.strip_suffix('\r').unwrap_or(row);
            let mut word = String::new();
            for grapheme in row.graphemes(true) {
                if matches!(grapheme, " " | "\t") {
                    self.kept(&word, style, wraps);
                    word.clear();
                    let cells = if grapheme == "\t" {
                        4 - self.used % 4
                    } else {
                        1
                    };
                    // Spaces at the end of a full row hang there.
                    if !bends || self.left + self.used + cells <= self.right {
                        self.write(&" ".repeat(cells), style, self.item);
                    }
                } else if !grapheme.chars().any(char::is_control) {
                    word.push_str(grapheme);
                }
            }
            self.kept(&word, style, wraps);
        }
    }
    fn kept(&mut self, word: &str, style: u16, wraps: bool) {
        if word.is_empty() {
            return;
        }
        let width = UnicodeWidthStr::width(word);
        self.longest = self.longest.max(width.min(WORD_FLOOR));
        // The arrow keys reach the end of a long line, unless another box covers it. The rest of
        // a line broken for that is set in under its own indentation, to be told from the next.
        let bends = wraps || self.fold;
        if !wraps && bends && std::mem::take(&mut self.fresh) {
            self.hang = self.margin + self.used + 2;
        }
        if bends && self.used > 0 && self.left + self.used + width > self.right {
            self.newline();
        }
        if !bends || self.left + width <= self.right {
            self.write(word, style, self.item);
        } else {
            self.cut(word, style, self.item);
        }
    }
}

/// The size a picture takes in a box `width` cells wide.
fn picture_size(
    picture: &Picture,
    pictures: Option<&Pictures>,
    width: usize,
) -> Option<(usize, usize)> {
    let style = crate::css::Style {
        picture: picture.size,
        max_width: picture.max_width,
        ..Default::default()
    };
    let room = width.max(2);
    picture_cells(pictures?, &picture.source, &style, Some(room), room)
}

/// Breaks `items` into lines at most `width` cells wide, with `room` saying where each row may
/// be written. Returns the lines and the widest unit that could not be split.
pub(super) fn break_lines(
    items: &[Item],
    pictures: Option<&Pictures>,
    width: usize,
    fold: bool,
    room: &mut Room<'_>,
) -> (Vec<Line>, usize, usize) {
    let margin = match items.first() {
        Some(Item::Marker {
            text, link: None, ..
        }) => UnicodeWidthStr::width(text.trim_end()) + 1,
        _ => 0,
    };
    let mut breaker = Breaker {
        lines: Vec::new(),
        line: Line::default(),
        used: 0,
        left: 0,
        right: 1,
        space: None,
        word: Word::default(),
        item: 0,
        glued: false,
        room,
        longest: 0,
        solid: 0,
        hang: margin,
        margin,
        fresh: true,
        fold,
    };
    breaker.open();
    for (index, item) in items.iter().enumerate() {
        breaker.item = index;
        match item {
            Item::Text { text, style, space } => match space {
                WhiteSpace::Normal => breaker.normal(text, *style, false),
                WhiteSpace::PreserveLines => breaker.normal(text, *style, true),
                WhiteSpace::Preserve => breaker.preserved(text, *style, false),
                WhiteSpace::PreserveWrap => breaker.preserved(text, *style, true),
            },
            Item::Space => {
                if !breaker.glued {
                    breaker.place();
                    breaker.space = Some(0);
                }
            }
            Item::Break => breaker.break_line(),
            Item::Marker {
                text,
                style,
                link,
                space_after,
            } => {
                if !breaker.glued {
                    breaker.place();
                }
                breaker.word.add(text, *style, index);
                breaker.word.links.extend(link);
                if *space_after {
                    breaker.word.add(" ", *style, index);
                }
                breaker.glued = true;
            }
            Item::Picture(picture) => match picture_size(picture, pictures, {
                // A link's number stands beside its picture, not on a row above it.
                let number = if breaker.glued { breaker.word.width } else { 0 };
                match width.checked_sub(number) {
                    Some(left) if left >= 3 => left,
                    _ => width,
                }
            }) {
                Some((columns, rows)) => {
                    if !breaker.glued {
                        breaker.place();
                    }
                    breaker.word.boxed = Some((index, columns, rows));
                    breaker.place();
                }
                // It cannot be drawn: its description is text like any other.
                None => {
                    let anchors = &mut breaker.word.anchors;
                    anchors.extend(picture.image.map(Anchor::Image));
                    anchors.extend(picture.videos.clone().map(Anchor::Video));
                    // An icon's column is too narrow for its description, which would be
                    // torn apart a few letters at a time.
                    let squeezed = width <= 8
                        && picture
                            .label
                            .split_whitespace()
                            .any(|word| UnicodeWidthStr::width(word) > width);
                    let label = if squeezed { "▪" } else { &picture.label };
                    breaker.normal(label, picture.style, false);
                }
            },
            Item::Anchor(anchor) => breaker.word.anchors.push(*anchor),
        }
    }
    breaker.place();
    if !breaker.line.fragments.is_empty()
        || !breaker.line.boxes.is_empty()
        || !breaker.line.links.is_empty()
        || !breaker.line.anchors.is_empty()
    {
        breaker.newline();
    }
    let (longest, solid) = (breaker.longest, breaker.solid);
    (breaker.lines, longest, solid)
}

/// Cells a line reaches to.
pub(super) fn extent(line: &Line) -> usize {
    let text = line.fragments.last().map_or(0, |last| {
        last.column + UnicodeWidthStr::width(last.text.trim_end())
    });
    let boxes = line.boxes.last().map_or(0, |b| b.1 + b.2);
    text.max(boxes)
}

fn align(lines: &mut [Line], side: u8, width: usize) {
    if side == 0 {
        return;
    }
    for line in lines {
        let spare = width.saturating_sub(extent(line));
        let shift = if side == 1 { spare / 2 } else { spare };
        line.fragments.iter_mut().for_each(|f| f.column += shift);
        line.boxes.iter_mut().for_each(|b| b.1 += shift);
        line.pieces.iter_mut().for_each(|p| p.1 += shift);
    }
}

/// The most that text which does not wrap insists on: a wider box than this gives way, and
/// the words wrap, since a screen cannot be scrolled sideways.
const UNWRAPPED: usize = 32;

/// Lays out an inline box: the leaf of the tree.
pub(super) fn layout(
    tree: &mut Tree,
    node: usize,
    inputs: LayoutInput,
    context: Option<&mut BlockContext<'_>>,
) -> LayoutOutput {
    /// Wide enough that nothing wraps.
    const UNBOUNDED: usize = 1 << 20;
    let Kind::Inline(inline) = &mut tree.nodes[node].kind else {
        return LayoutOutput::from_outer_size(Size::ZERO);
    };
    let known = inputs.known_dimensions.width.map(|w| w.max(0.0) as usize);
    let width = known.unwrap_or(match inputs.available_space.width {
        AvailableSpace::Definite(w) => w.max(0.0) as usize,
        AvailableSpace::MinContent => 0,
        AvailableSpace::MaxContent => UNBOUNDED,
    });
    // Clipped text is set on one line and cut; other text that asks for one line still
    // wraps in a box too narrow for it, since a screen cannot be scrolled sideways.
    let context = context.filter(|context| context.has_floats());
    let mut room = |row: usize| match &context {
        Some(context) => {
            let mut y = row as f32;
            // Rows too narrow for a word are left to the floats.
            for _ in 0..512 {
                let slot = context.find_content_slot(y, 1.0, Clear::None, None);
                let (left, room) = (slot.x.max(0.0) as usize, slot.width.max(0.0) as usize);
                if room >= (width / 3).clamp(8, 16).min(width) {
                    return (slot.y.max(y).round().max(0.0) as usize, left, left + room);
                }
                y += 1.0;
            }
            (row, 0, width)
        }
        None => (row, 0, width),
    };
    let (mut lines, longest, solid) = break_lines(
        &inline.items,
        inline.pictures.as_deref(),
        width.max(1),
        inline.fold,
        &mut room,
    );
    let natural = lines.iter().map(extent).max().unwrap_or(0);
    let longest = if inline.nowrap {
        // How far text that does not wrap insists on its width.
        let (unbroken, ..) = break_lines(
            &inline.items,
            inline.pictures.as_deref(),
            UNBOUNDED,
            false,
            &mut |row| (row, 0, UNBOUNDED),
        );
        let unbroken = unbroken.iter().map(extent).max().unwrap_or(0);
        unbroken.min(UNWRAPPED)
    } else {
        longest
    };
    let outer = known.unwrap_or(match inputs.available_space.width {
        AvailableSpace::Definite(w) => natural.min(w.max(0.0) as usize),
        AvailableSpace::MinContent => longest,
        AvailableSpace::MaxContent => natural,
    });
    let height = lines.last().map_or(0, |line| line.y + line.height);
    if inputs.run_mode == RunMode::PerformLayout {
        if width < UNBOUNDED {
            align(&mut lines, inline.align, outer);
        }
        inline.lines = lines;
        inline.solid = solid;
    }
    let size = Size {
        width: outer as f32,
        height: inputs.known_dimensions.height.unwrap_or(height as f32),
    };
    let mut output = LayoutOutput::from_outer_size(size);
    output.baselines.first = Some(0.0);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Item {
        Item::Text {
            text: text.into(),
            style: 0,
            space: WhiteSpace::Normal,
        }
    }

    fn rows(items: &[Item], width: usize) -> Vec<String> {
        let (lines, ..) = break_lines(items, None, width, false, &mut |row| (row, 0, width));
        lines
            .iter()
            .map(|line| {
                let mut row = String::new();
                for fragment in &line.fragments {
                    let used = UnicodeWidthStr::width(row.as_str());
                    row.extend(std::iter::repeat_n(' ', fragment.column - used));
                    row.push_str(&fragment.text);
                }
                row
            })
            .collect()
    }

    #[test]
    fn words_wrap_and_spaces_between_elements_count_once() {
        assert_eq!(
            rows(&[text("  one two  "), text("three "), text(" four")], 9),
            ["one two", "three", "four"]
        );
        assert_eq!(
            rows(&[text("Sign in"), Item::Space, text("Sign up")], 40),
            ["Sign in Sign up"]
        );
        assert_eq!(
            rows(&[text("inter"), text("national")], 40),
            ["international"]
        );
        assert_eq!(
            rows(&[text("a"), Item::Break, Item::Break, text("b")], 40),
            ["a", "", "b"]
        );
    }

    #[test]
    fn a_marker_never_ends_a_line_alone() {
        let marker = |number: &str| Item::Marker {
            text: number.into(),
            style: 0,
            link: Some(0),
            space_after: false,
        };
        assert_eq!(
            rows(&[text("go to "), marker("[1]"), text("the page")], 11),
            ["go to", "[1]the page"]
        );
        assert_eq!(rows(&[marker("[1]"), text("  Docs")], 40), ["[1] Docs"]);
        let bullet = Item::Marker {
            text: "•".into(),
            style: 0,
            link: None,
            space_after: true,
        };
        assert_eq!(
            rows(&[bullet, marker("[2]"), text("Item")], 40),
            ["• [2]Item"]
        );
    }

    #[test]
    fn long_and_wide_words_stay_inside_the_box() {
        assert_eq!(
            rows(&[text("see /usr/share/metis")], 12),
            ["see", "/usr/share/", "metis"]
        );
        let long = "x".repeat(25);
        assert_eq!(rows(&[text(&long)], 10).len(), 3);
        // CJK takes two cells, a combining mark none.
        assert_eq!(
            rows(&[text("漢字漢字 e\u{301}")], 6),
            ["漢字漢", "字 e\u{301}"]
        );
        for row in rows(&[text("Tiếng Việt có dấu 👨‍👩‍👧 kéo dài")], 5) {
            assert!(UnicodeWidthStr::width(row.as_str()) <= 5, "{row}");
        }
    }

    #[test]
    fn preformatted_text_keeps_its_spaces() {
        let pre = |wraps: bool| Item::Text {
            text: "  let x = 1;\n\ty".into(),
            style: 0,
            space: if wraps {
                WhiteSpace::PreserveWrap
            } else {
                WhiteSpace::Preserve
            },
        };
        assert_eq!(rows(&[pre(false)], 5), ["  let x = 1;", "    y"]);
        assert_eq!(rows(&[pre(true)], 8), ["  let x ", "= 1;", "    y"]);
        // Code in a sentence that keeps its own spaces stays apart from the words around it.
        let code = Item::Text {
            text: "Vec".into(),
            style: 0,
            space: WhiteSpace::PreserveWrap,
        };
        let sentence = [text("A "), code, text(" of nodes")];
        assert_eq!(rows(&sentence, 40), ["A Vec of nodes"]);
        let narrow = rows(&sentence, 3);
        assert_eq!(narrow[0].trim_end(), "A");
        assert_eq!(narrow[1], "Vec");
    }

    #[test]
    fn a_number_is_never_cut_in_a_narrow_box() {
        let items = [
            Item::Marker {
                text: "[15]".into(),
                style: 0,
                link: None,
                space_after: false,
            },
            Item::Text {
                text: "△53".into(),
                style: 0,
                space: WhiteSpace::Normal,
            },
        ];
        let (lines, ..) = break_lines(&items, None, 5, false, &mut |row| (row, 0, 5));
        let text: Vec<_> = lines
            .iter()
            .map(|line| {
                line.fragments
                    .iter()
                    .map(|f| f.text.as_str())
                    .collect::<String>()
            })
            .collect();
        assert_eq!(text, ["[15]", "△53"]);
        let numbers = [self::text("[8][9][10]")];
        assert_eq!(rows(&numbers, 5), ["[8]", "[9]", "[10]"]);
        // The space between a number and its word does not make the word too long.
        let button = [
            Item::Marker {
                text: "[18]".into(),
                style: 0,
                link: Some(0),
                space_after: true,
            },
            self::text("More"),
        ];
        assert_eq!(rows(&button, 4), ["[18]", "More"]);
    }
}
