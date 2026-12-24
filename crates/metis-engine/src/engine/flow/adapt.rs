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
            let squeezed = child.decor.chars > PROSE && size < SQUEEZED;
            let outside = child.decor.chars > 0 && child.layout.location.x + size > width + 1.0;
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
