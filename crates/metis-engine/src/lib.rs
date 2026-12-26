//! Bounded document layout, scripting and worker protocol for Metis.
pub mod blocklist;
pub mod colors;
pub mod csp;
pub mod css;
pub mod css_import;
mod css_rules;
mod css_variables;
pub mod engine;
pub mod environment;
pub mod forms;
mod html_tree;
pub use html_tree::javascript_type;
pub mod limits;
pub mod media;
pub mod protocol;
pub mod runtime;

/// Cell dimensions shared by layout and the document's CSS pixel viewport.
/// Width-only embedders and older protocol messages use 24 document rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub(crate) columns: usize,
    pub(crate) rows: usize,
}
impl Viewport {
    pub fn new(columns: usize, rows: usize) -> Self {
        Self {
            columns: columns.clamp(10, 240),
            rows: rows.clamp(1, 240),
        }
    }
}
impl From<usize> for Viewport {
    fn from(columns: usize) -> Self {
        Self::new(columns, 24)
    }
}
