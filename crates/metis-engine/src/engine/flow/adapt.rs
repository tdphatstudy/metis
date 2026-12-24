//! The only rules a terminal needs that a browser does not. A screen cannot be scrolled
//! sideways and a cell is large, so boxes that would leave a column of broken words are
//! given room below each other instead.
use super::tree::{Kind, Tree};

/// A column this narrow cannot hold running text.
const SQUEEZED: f32 = 12.0;
/// Text enough to be running text.
const PROSE: usize = 24;
/// Cells a column of text is given when its row wraps.
const COMFORT: usize = 30;

/// Rewrites rows and grids whose items came out unreadable. Returns whether anything changed
/// and the layout has to be computed again.
pub(super) fn make_readable(tree: &mut Tree) -> bool {
    let mut changed = false;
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
                || child.decor.chars > 8 && size < SQUEEZED * 0.6;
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
                let child = &mut tree.nodes[child];
                let wanted = child.decor.chars.min(COMFORT).min(width.max(1.0) as usize);
                if wanted > 0 {
                    child.style.min_size.width = taffy::LengthPercentageAuto::length(wanted as f32);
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

/// Gives words that ended up touching a cell between them. Runs on a finished layout, so that
/// rows which have just wrapped are seen too.
pub(super) fn keep_apart(tree: &mut Tree) -> bool {
    (0..tree.nodes.len()).fold(false, |changed, index| separate(tree, index) | changed)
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
    let touching = node.children.windows(2).any(|pair| {
        let [left, right] = [&tree.nodes[pair[0]], &tree.nodes[pair[1]]];
        let plain = |node: &super::tree::Node| {
            // Single letters are a word spelled out in boxes; anything longer is its own.
            (node.decor.action || node.decor.chars > 2)
                && node.decor.sides.is_none()
                && node.decor.background.is_none()
                && node.style.padding.left == taffy::LengthPercentage::length(0.0)
                && node.style.padding.right == taffy::LengthPercentage::length(0.0)
        };
        plain(left)
            && plain(right)
            // Words that do not fill their box already have room after them.
            && left.decor.chars as f32 >= left.layout.size.width
            && left.layout.location.y == right.layout.location.y
            && left.layout.location.x + left.layout.size.width >= right.layout.location.x
    });
    if touching {
        tree.nodes[index].style.gap.width = taffy::LengthPercentage::length(1.0);
    }
    touching
}
