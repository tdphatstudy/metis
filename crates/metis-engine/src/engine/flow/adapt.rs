//! The only rules a terminal needs that a browser does not. A screen cannot be scrolled
//! sideways and a cell is large, so boxes that would leave a column of broken words are
//! given room below each other instead.
use super::inline::{extent, Item};
use super::tree::{Kind, Tree};
use crate::css::WhiteSpace;
use std::collections::HashMap;

/// A column this narrow cannot hold running text.
const SQUEEZED: f32 = 12.0;
/// Text enough to be running text.
const PROSE: usize = 24;
/// Cells a column of text is given when its row wraps.
const COMFORT: usize = 30;

/// Rewrites rows and grids whose items came out unreadable. Returns whether anything changed
/// and the layout has to be computed again.
pub(super) fn make_readable(tree: &mut Tree) -> bool {
    let grown = fit_words(tree);
    let mut changed = !grown.is_empty();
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
        let width = node.layout.size.width;
        let unreadable = node.children.iter().any(|&child| {
            let child = &tree.nodes[child];
            let size = child.layout.size.width;
            let squeezed = child.decor.chars > PROSE && size < SQUEEZED
                || !node.decor.divided && child.decor.chars > 8 && size < SQUEEZED * 0.6;
            // Content pushed past either edge cannot be scrolled to.
            let outside = child.decor.chars > 0
                && (child.layout.location.x + size > width + 1.0 || child.layout.location.x < -0.5);
            squeezed || outside
        });
        // A table keeps its columns: rows that came apart could not be read at all.
        if !unreadable || node.style.grid_template_columns.len() > 6 && !row {
            continue;
        }
        changed = true;
        if row {
            tree.nodes[index].style.flex_wrap = taffy::FlexWrap::Wrap;
            for at in 0..tree.nodes[index].children.len() {
                let child = tree.nodes[index].children[at];
                let words = grown.get(&child).copied().unwrap_or(0.0);
                let child = &mut tree.nodes[child];
                let wanted = child.decor.chars.min(COMFORT).min(width.max(1.0) as usize);
                if wanted > 0 {
                    child.style.min_size.width =
                        taffy::LengthPercentageAuto::length(words.max(wanted as f32));
                }
                child.style.flex_shrink = 1.0;
            }
        } else {
            tree.nodes[index].style.display = taffy::Display::Block;
            tree.nodes[index].kind = Kind::Block;
        }
    }
    changed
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
        let stated = |mut at: usize| {
            for _ in 0..8 {
                let Some(node) = tree.nodes.get(at) else {
                    return false;
                };
                if node.style.size.width != taffy::Dimension::auto()
                    || node.style.max_size.width != taffy::LengthPercentageAuto::auto()
                {
                    return true;
                }
                at = parents[at];
                if tree
                    .nodes
                    .get(at)
                    .is_some_and(|node| matches!(node.kind, Kind::Grid))
                {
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
pub(super) fn keep_apart(tree: &mut Tree) -> bool {
    (0..tree.nodes.len()).fold(false, |changed, index| separate(tree, index) | changed)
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
