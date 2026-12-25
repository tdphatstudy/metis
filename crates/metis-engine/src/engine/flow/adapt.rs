//! The only rules a terminal needs that a browser does not. A screen cannot be scrolled
//! sideways and a cell is large, so boxes that would leave a column of broken words are
//! given room below each other instead.
use super::inline::{extent, Item};
use super::tree::{Kind, Tree};
use crate::css::WhiteSpace;
use std::collections::{HashMap, HashSet};

/// A column this narrow cannot hold running text.
const SQUEEZED: f32 = 12.0;
/// Text enough to be running text.
const PROSE: usize = 24;
/// Cells a column of text is given when its row wraps.
const COMFORT: usize = 30;

/// Rewrites rows and grids whose items came out unreadable. Returns whether anything changed
/// and the layout has to be computed again. `touched` gathers the boxes that were given room.
pub(super) fn make_readable(tree: &mut Tree, touched: &mut HashSet<usize>) -> bool {
    part(tree, touched, None)
}

/// Room given inside a row can push the row around it over its neighbours: those whose words
/// now cover each other are parted too. A row that got a line of its own can still be wider
/// than that line, and would leave the page on one side or the other.
pub(super) fn uncover(tree: &mut Tree, touched: &mut HashSet<usize>) -> bool {
    let parents = parents(tree);
    let mut around = HashSet::new();
    for &index in touched.iter() {
        let mut at = index;
        while at != usize::MAX && around.insert(at) {
            at = parents[at];
        }
        around.extend(&tree.nodes[index].children);
    }
    !around.is_empty() && part(tree, touched, Some(around))
}

fn part(tree: &mut Tree, touched: &mut HashSet<usize>, around: Option<HashSet<usize>>) -> bool {
    let grown = fit_words(tree);
    let mut changed = !grown.is_empty();
    let parents = parents(tree);
    touched.extend(grown.keys());
    for index in 0..tree.nodes.len() {
        let node = &tree.nodes[index];
        let row = matches!(node.kind, Kind::Flex)
            && matches!(
                node.style.flex_direction,
                taffy::FlexDirection::Row | taffy::FlexDirection::RowReverse
            );
        if !row && !matches!(node.kind, Kind::Grid) {
            continue;
        }
        let mut width = node.layout.size.width;
        if around
            .as_ref()
            .is_some_and(|around| !around.contains(&index))
        {
            continue;
        }
        // Content pushed past either edge cannot be scrolled to.
        let outside = |child: &super::tree::Node| {
            child.decor.chars > 0
                && (child.layout.location.x + child.layout.size.width > width + 1.0
                    || child.layout.location.x < -0.5)
        };
        let unreadable = if around.is_some() {
            covers_itself(tree, &node.children)
                || row
                    && !touched.contains(&index)
                    && node
                        .children
                        .iter()
                        .any(|&child| outside(&tree.nodes[child]))
        } else {
            node.children.iter().any(|&child| {
                let child = &tree.nodes[child];
                let size = child.layout.size.width;
                let squeezed = child.decor.chars > PROSE && size < SQUEEZED
                    || !node.decor.divided && child.decor.chars > 8 && size < SQUEEZED * 0.6;
                squeezed || outside(child)
            })
        };
        // A table keeps its columns: rows that came apart could not be read at all.
        if !unreadable || node.style.grid_template_columns.len() > 6 && !row {
            continue;
        }
        changed = true;
        touched.insert(index);
        if row && around.is_none() {
            if let Some(whole) = beside_floats(tree, parents[index], index) {
                tree.nodes[index].style.clear = taffy::Clear::Both;
                width = whole;
            }
        }
        if row {
            let mut least = 0.0_f32;
            let reach: Vec<usize> = match around {
                Some(_) => tree.nodes[index]
                    .children
                    .iter()
                    .map(|&child| {
                        let left = tree.nodes[child].layout.location.x as i64;
                        let ends = words(tree, child).into_iter().map(|place| place.2 - left);
                        ends.max().unwrap_or(0).max(0) as usize
                    })
                    .collect(),
                None => Vec::new(),
            };
            tree.nodes[index].style.flex_wrap = taffy::FlexWrap::Wrap;
            for at in 0..tree.nodes[index].children.len() {
                let child = tree.nodes[index].children[at];
                let words = grown.get(&child).copied().unwrap_or(0.0);
                let child = &mut tree.nodes[child];
                let wanted = match around {
                    // Its words as they were laid out: nothing less keeps them clear.
                    Some(_) => reach.get(at).copied().unwrap_or(0),
                    None => child.decor.chars.min(COMFORT),
                };
                let wanted = wanted.min(width.max(1.0) as usize);
                if wanted > 0 {
                    let wanted = words.max(wanted as f32);
                    child.style.min_size.width = taffy::LengthPercentageAuto::length(wanted);
                    least = least.max(wanted);
                }
                child.style.flex_shrink = 1.0;
            }
            // A row allowed to shrink to nothing would now shrink under its own items.
            let row = &mut tree.nodes[index].style;
            if row.min_size.width != taffy::LengthPercentageAuto::auto() && least <= width {
                row.min_size.width = taffy::LengthPercentageAuto::length(least);
            }
        } else if around.is_some() || !widen_items(tree, index) {
            tree.nodes[index].style.display = taffy::Display::Block;
            tree.nodes[index].kind = Kind::Block;
        }
    }
    changed
}

/// Gives the squeezed items of a grid the width their text needs, when the others of their row
/// can spare it. Returns whether that was enough.
fn widen_items(tree: &mut Tree, index: usize) -> bool {
    let grid = &tree.nodes[index];
    let room = grid.layout.content_box_width();
    let mut wider = Vec::new();
    for &item in &grid.children {
        let node = &tree.nodes[item];
        let (left, size) = (node.layout.location.x, node.layout.size);
        if node.decor.chars > 0 && (left < -0.5 || left + size.width > grid.layout.size.width + 1.0)
        {
            return false;
        }
        let needs = node.decor.chars.min(COMFORT) as f32;
        let few = node.decor.chars <= PROSE && size.width < SQUEEZED * 0.6;
        // Text long enough for a column of its own is not a button to make room for.
        if node.decor.chars > PROSE && size.width < SQUEEZED {
            return false;
        }
        if !few || node.decor.chars <= 8 {
            continue;
        }
        let top = node.layout.location.y;
        let others: f32 = grid
            .children
            .iter()
            .filter(|&&other| other != item)
            .map(|&other| &tree.nodes[other])
            .filter(|other| {
                let from = other.layout.location.y;
                from < top + size.height && top < from + other.layout.size.height
            })
            .map(|other| (other.decor.chars.min(COMFORT) as f32).min(other.layout.size.width) + 2.0)
            .sum();
        if others + needs > room {
            return false;
        }
        wider.push((item, needs));
    }
    for &(item, needs) in &wider {
        tree.nodes[item].style.min_size.width = taffy::LengthPercentageAuto::length(needs);
    }
    !wider.is_empty()
}

/// The width a row would have below the floats it stands beside, when they leave it less than
/// half of that. A browser moves a row down too when its items do not fit beside them.
fn beside_floats(tree: &Tree, parent: usize, index: usize) -> Option<f32> {
    let around = tree.nodes.get(parent)?;
    let row = &tree.nodes[index];
    let whole = around.layout.content_box_width();
    let floats = around
        .children
        .iter()
        .take_while(|&&child| child != index)
        .any(|&child| {
            let style = &tree.nodes[child].style;
            style.float != taffy::Float::None && style.position != taffy::Position::Absolute
        });
    let free = row.style.float == taffy::Float::None
        && row.style.size.width == taffy::Dimension::auto()
        && matches!(around.kind, Kind::Block);
    (free && floats && row.layout.size.width * 2.0 < whole).then_some(whole)
}

/// A link's number is wider than the picture or the icon it stands for, and one broken in two
/// ("[1" over "3]") cannot be typed. A browser lets a word stick out of a button too small for
/// it; here it would come out as "Settin" over "gs". Boxes whose stated width is narrower than
/// what they hold grow to it. Returns the new least width of each.
fn fit_words(tree: &mut Tree) -> HashMap<usize, f32> {
    let parents = parents(tree);
    let edges = |node: &super::tree::Node| {
        let (padding, border) = (node.layout.padding, node.layout.border);
        padding.left + padding.right + border.left + border.right
    };
    let mut grown = HashMap::new();
    for index in 0..tree.nodes.len() {
        let Kind::Inline(inline) = &tree.nodes[index].kind else {
            continue;
        };
        let width = tree.nodes[index].layout.size.width;
        let number = inline
            .items
            .iter()
            .map(|item| match item {
                Item::Marker {
                    text,
                    link: Some(_),
                    ..
                } => text.len(),
                _ => 0,
            })
            .max()
            .unwrap_or(0) as f32;
        let word = inline.solid.min(super::super::WORD_FLOOR) as f32;
        // The columns of a grid are shared out: an item that grew would cover its neighbour.
        let stated =
            |mut at: usize| {
                for _ in 0..8 {
                    let Some(node) = tree.nodes.get(at) else {
                        return false;
                    };
                    if node.style.size.width != taffy::Dimension::auto()
                        || node.style.max_size.width != taffy::LengthPercentageAuto::auto()
                        || node.style.min_size.width != taffy::LengthPercentageAuto::auto()
                    {
                        return true;
                    }
                    at = parents[at];
                    if tree.nodes.get(at).is_some_and(|node| {
                        matches!(node.kind, Kind::Grid) && node.children.len() > 1
                    }) {
                        return false;
                    }
                }
                false
            };
        // Padding can leave a button no room at all; text without a number there is meant to be
        // out of sight.
        let shown = width > 0.0 || number > 0.0;
        let wanted = if word > width && shown && stated(parents[index]) {
            number.max(word)
        } else {
            number
        };
        let mut missing = wanted - width;
        let mut at = parents[index];
        // The boxes around the one that is too small follow.
        for _ in 0..8 {
            if missing <= 0.0 || at == usize::MAX {
                break;
            }
            let node = &mut tree.nodes[at];
            let wanted = node.layout.size.width + missing;
            let least = match node.style.box_sizing {
                taffy::BoxSizing::BorderBox => wanted,
                taffy::BoxSizing::ContentBox => wanted - edges(node),
            };
            let most = grown.entry(at).or_insert(0.0_f32);
            *most = most.max(least);
            node.style.min_size.width = taffy::LengthPercentageAuto::length(*most);
            at = parents[at];
            if let Some(outer) = tree.nodes.get(at) {
                missing = wanted + edges(outer) - outer.layout.size.width;
            }
        }
    }
    grown
}

/// The box around each box; `usize::MAX` for the outermost.
fn parents(tree: &Tree) -> Vec<usize> {
    let mut parents = vec![usize::MAX; tree.nodes.len()];
    for (index, node) in tree.nodes.iter().enumerate() {
        for &child in &node.children {
            parents[child] = index;
        }
    }
    parents
}

/// Code keeps its long lines whole, for the arrow keys to follow. Where another box stands on
/// the same rows further right, one of the two would be covered: that code is broken instead.
pub(super) fn fold_code(tree: &mut Tree) -> bool {
    let parents = parents(tree);
    let mut folded = false;
    for index in 0..tree.nodes.len() {
        let Kind::Inline(inline) = &tree.nodes[index].kind else {
            continue;
        };
        let size = tree.nodes[index].layout.size;
        let reach = inline.lines.iter().map(extent).max().unwrap_or(0) as f32;
        let code = |item: &Item| matches!(item, Item::Text { space, .. } if *space == WhiteSpace::Preserve);
        if inline.fold || reach <= size.width || !inline.items.iter().any(code) {
            continue;
        }
        // The box and the end of its longest line, seen from one ancestor after another.
        let (mut left, mut right, mut top) = (size.width, reach, 0.0);
        let mut at = index;
        let covered = loop {
            let here = tree.nodes[at].layout.location;
            (left, right, top) = (left + here.x, right + here.x, top + here.y);
            let parent = parents[at];
            if parent == usize::MAX {
                break false;
            }
            let beside = tree.nodes[parent].children.iter().any(|&other| {
                let node = &tree.nodes[other];
                let (place, area) = (node.layout.location, node.layout.size);
                other != at
                    && (node.decor.chars > 0 || node.decor.background.is_some())
                    && place.x >= left - 0.5
                    && place.x < right
                    && place.y < top + size.height
                    && place.y + area.height > top
            });
            if beside {
                break true;
            }
            at = parent;
        };
        if let (true, Kind::Inline(inline)) = (covered, &mut tree.nodes[index].kind) {
            inline.fold = true;
            folded = true;
        }
    }
    folded
}

/// Gives words that ended up touching a cell between them. Runs on a finished layout, so that
/// rows which have just wrapped are seen too.
pub(super) fn keep_apart(tree: &mut Tree, touched: &mut HashSet<usize>) -> bool {
    let rows: Vec<usize> = (0..tree.nodes.len())
        .filter(|&index| separate(tree, index))
        .collect();
    touched.extend(&rows);
    !rows.is_empty()
}

/// How far right of its own edge the text in a box reaches.
fn drawn(tree: &Tree, index: usize) -> f32 {
    let node = &tree.nodes[index];
    if let Kind::Inline(inline) = &node.kind {
        return inline.lines.iter().map(extent).max().unwrap_or(0) as f32;
    }
    node.children
        .iter()
        .map(|&child| tree.nodes[child].layout.location.x + drawn(tree, child))
        .fold(0.0, f32::max)
}

/// Padding of a few pixels rounds to no cell at all, so neighbours in a row can end up as one
/// word ("123456" for six page buttons). A row whose words touch is given a cell between items.
fn separate(tree: &mut Tree, index: usize) -> bool {
    let node = &tree.nodes[index];
    let row = matches!(node.kind, Kind::Flex)
        && matches!(node.style.flex_direction, taffy::FlexDirection::Row)
        || matches!(node.kind, Kind::Grid);
    if !row || node.style.gap.width != taffy::LengthPercentage::length(0.0) {
        return false;
    }
    // In a grid that fills column by column, neighbours are not next to each other in the list.
    let mut placed: Vec<usize> = node.children.iter().copied().take(512).collect();
    placed.sort_by_key(|&child| {
        let at = tree.nodes[child].layout.location;
        (at.y as i64, at.x as i64)
    });
    let touching = placed.windows(2).any(|pair| {
        let [left, right] = [&tree.nodes[pair[0]], &tree.nodes[pair[1]]];
        let plain = |node: &super::tree::Node| {
            // Single letters are a word spelled out in boxes; anything longer is its own.
            (node.decor.action || node.decor.chars > 2)
                && node.decor.sides.is_none()
                && node.style.padding.left == taffy::LengthPercentage::length(0.0)
                && node.style.padding.right == taffy::LengthPercentage::length(0.0)
        };
        plain(left)
            && plain(right)
            // Boxes of one colour read as one; different colours already tell them apart.
            && left.decor.background == right.decor.background
            && left.layout.location.y == right.layout.location.y
            // Words that stop short of their box's edge already have room after them.
            && left.layout.location.x + drawn(tree, pair[0]) >= right.layout.location.x
    });
    if touching {
        tree.nodes[index].style.gap.width = taffy::LengthPercentage::length(1.0);
    }
    touching
}

/// Items of a grid may share a cell, set apart by a few pixels or by where they align in it.
/// In cells those differences vanish and one item's words cover the other's: the later one
/// goes below. Items without words (a picture under a caption) are left as they are.
pub(super) fn part_words(tree: &mut Tree) -> bool {
    let mut changed = false;
    for index in 0..tree.nodes.len() {
        if !matches!(tree.nodes[index].kind, Kind::Grid) {
            continue;
        }
        let items: Vec<usize> = tree.nodes[index]
            .children
            .iter()
            .copied()
            .filter(|&child| tree.nodes[child].decor.chars > 0)
            .take(24)
            .collect();
        // How far down each item was moved, to stack three in one cell.
        let mut moved = vec![0.0_f32; items.len()];
        let places: Vec<_> = items.iter().map(|&item| words(tree, item)).collect();
        for at in 1..items.len() {
            let under: Vec<usize> = (0..at)
                .filter(|&earlier| cross(&places[at], &places[earlier]))
                .collect();
            for &earlier in &under {
                let node = &mut tree.nodes[items[earlier]];
                node.style.align_self = Some(taffy::AlignItems::START);
                moved[at] = moved[at].max(moved[earlier] + node.layout.size.height);
            }
            if !under.is_empty() {
                let style = &mut tree.nodes[items[at]].style;
                style.align_self = Some(taffy::AlignItems::START);
                style.margin.top = taffy::LengthPercentageAuto::length(moved[at]);
                changed = true;
            }
        }
    }
    changed
}

/// Whether the words of one item lie on those of another.
fn covers_itself(tree: &Tree, items: &[usize]) -> bool {
    let places: Vec<_> = items
        .iter()
        .take(24)
        .map(|&item| words(tree, item))
        .collect();
    (1..places.len()).any(|at| (0..at).any(|earlier| cross(&places[at], &places[earlier])))
}

/// Columns pinned beside a page that left no margin for them get rows of their own.
pub(super) fn unpin(tree: &mut Tree, root: usize, asides: &[usize]) -> bool {
    let mut changed = false;
    for &aside in asides {
        // The columns its words take in each row, from the page's corner.
        let mut taken: HashMap<i64, (i64, i64)> = HashMap::new();
        let mut covered = false;
        // The first round finds the column itself; the second everything else.
        for own in [true, false] {
            let mut open = vec![(root, 0.0, 0.0, false)];
            while let Some((index, x, y, inside)) = open.pop() {
                let node = &tree.nodes[index];
                let inside = inside || index == aside;
                let (x, y) = (x + node.layout.location.x, y + node.layout.location.y);
                if let (Kind::Inline(inline), true) = (&node.kind, inside == own) {
                    for line in &inline.lines {
                        let row = y as i64 + line.y as i64;
                        for fragment in &line.fragments {
                            let text = fragment.text.trim_end();
                            let wide = unicode_width::UnicodeWidthStr::width(text) as i64;
                            let from = x as i64 + fragment.column as i64;
                            if wide == 0 {
                                continue;
                            }
                            if own {
                                let span = taken.entry(row).or_insert((from, from + wide));
                                *span = (span.0.min(from), span.1.max(from + wide));
                            } else {
                                covered |= taken
                                    .get(&row)
                                    .is_some_and(|span| from < span.1 && span.0 < from + wide);
                            }
                        }
                    }
                }
                open.extend(node.children.iter().map(|&child| (child, x, y, inside)));
            }
        }
        if covered {
            tree.nodes[aside].style.size.height = taffy::Dimension::auto();
            changed = true;
        }
    }
    changed
}

/// Row, first column and the one after the last of some words.
type Place = (i64, i64, i64);

fn cross(some: &[Place], others: &[Place]) -> bool {
    some.iter()
        .any(|a| others.iter().any(|b| a.0 == b.0 && a.1 < b.2 && b.1 < a.2))
}

/// Where the words of a box lie, from its container's corner.
fn words(tree: &Tree, index: usize) -> Vec<Place> {
    let mut found = Vec::new();
    let mut open = vec![(index, 0.0, 0.0, (f32::MIN, f32::MAX), 0)];
    while let Some((index, x, y, clip, depth)) = open.pop() {
        if found.len() >= 256 || depth > 64 {
            break;
        }
        let node = &tree.nodes[index];
        let (x, y) = (x + node.layout.location.x, y + node.layout.location.y);
        // Pictures that a box around them cuts off are not drawn (`paint`).
        let width = node.layout.size.width;
        if width > 0.0 && node.decor.chars == 0 && (x >= clip.1 || x + width <= clip.0) {
            continue;
        }
        let clip = if node.decor.clips && width > 0.0 {
            (clip.0.max(x), clip.1.min(x + width))
        } else {
            clip
        };
        if let Kind::Inline(inline) = &node.kind {
            for line in inline.lines.iter().take(64) {
                for fragment in &line.fragments {
                    let text = fragment.text.trim_end();
                    if !text.trim().is_empty() {
                        let from = x as i64 + fragment.column as i64;
                        let wide = unicode_width::UnicodeWidthStr::width(text) as i64;
                        found.push((y as i64 + line.y as i64, from, from + wide));
                    }
                }
            }
        }
        open.extend(
            node.children
                .iter()
                .map(|&child| (child, x, y, clip, depth + 1)),
        );
    }
    found
}
