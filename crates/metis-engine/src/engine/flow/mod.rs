//! Layout as a tree of boxes: styles become boxes, taffy places them, and the placed boxes are
//! painted onto the grid of terminal cells.
mod adapt;
mod boxes;
mod drawing;
mod inline;
mod paint;
mod style;
mod tree;

pub use drawing::{DRAWING, UNNAMED};

use super::postprocess::{compact_blank_runs, drop_empty_bullets, drop_invisible_text_colors};
use super::{links, scopes, Page, Pictures};
use anyhow::Result;
use std::rc::Rc;

pub(super) struct Document<'a> {
    pub(super) html: &'a scraper::Html,
    pub(super) sheet: &'a scopes::Sheets,
    pub(super) policy: &'a crate::csp::Policy,
    pub(super) links: &'a links::Index,
    pub(super) pictures: Option<Rc<Pictures>>,
    pub(super) live: bool,
    pub(super) row: usize,
}

/// Lays `document` out `width` cells wide. `page` carries what its head said.
pub(super) fn render(document: Document<'_>, page: Page, width: usize) -> Result<Page> {
    let width = width.clamp(10, 240);
    let source = boxes::Source {
        sheet: document.sheet,
        policy: document.policy,
        links: document.links,
        pictures: document.pictures,
        live: document.live,
        row: document.row,
    };
    let mut builder = boxes::Builder::new(page, source);
    let root = builder.build(document.html.tree.root(), width)?;
    builder.tree.compute(root, width);
    let mut touched = std::collections::HashSet::new();
    if adapt::make_readable(&mut builder.tree, &mut touched) {
        builder.tree.compute(root, width);
    }
    if adapt::part_words(&mut builder.tree) {
        builder.tree.compute(root, width);
    }
    if adapt::keep_apart(&mut builder.tree, &mut touched) {
        builder.tree.compute(root, width);
    }
    for _ in 0..2 {
        if !adapt::uncover(&mut builder.tree, &mut touched) {
            break;
        }
        builder.tree.compute(root, width);
    }
    if adapt::unpin(&mut builder.tree, root, &builder.asides) {
        builder.tree.compute(root, width);
    }
    if adapt::fold_code(&mut builder.tree) {
        builder.tree.compute(root, width);
    }
    let mut page = paint::paint(
        &builder.tree,
        root,
        &builder.pinned,
        &builder.overlays,
        &builder.styles,
        builder.page,
    )?;
    super::postprocess::flatten_colors(&mut page);
    drop_empty_bullets(&mut page);
    compact_blank_runs(&mut page);
    drop_invisible_text_colors(&mut page);
    page.validate()?;
    Ok(page)
}

#[cfg(test)]
mod tests;
