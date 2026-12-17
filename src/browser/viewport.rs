//! One mapping from document lines to terminal rows for drawing, paging and clicks.
use super::{view, Page};

#[derive(Clone, Copy, Default)]
pub(super) struct Viewport {
    pub scroll: u16,
    flow_lines: usize,
    flow_height: u16,
    dock: u16,
}

impl Viewport {
    pub fn new(page: &Page, height: u16, scroll: u16) -> Self {
        let dock = view::dock_rows(page, usize::from(height)) as u16;
        let mut viewport = Self {
            scroll: 0,
            flow_lines: page.lines.len() - usize::from(dock),
            flow_height: height - dock,
            dock,
        };
        viewport.scroll = viewport.clamp(usize::from(scroll));
        viewport
    }

    fn clamp(self, line: usize) -> u16 {
        let last = self
            .flow_lines
            .saturating_sub(usize::from(self.flow_height));
        line.min(last).min(usize::from(u16::MAX)) as u16
    }

    /// Each region gives the start row on screen, height and first document line.
    /// A short page leaves an unpainted, unclickable gap before a pinned dock.
    pub fn regions(self) -> [(u16, u16, usize); 2] {
        let start = usize::from(self.scroll);
        let visible = (self.flow_lines - start).min(usize::from(self.flow_height));
        [
            (0, visible as u16, start),
            (self.flow_height, self.dock, self.flow_lines),
        ]
    }

    pub fn line_at(self, row: u16) -> Option<usize> {
        self.regions().into_iter().find_map(|(top, height, start)| {
            let offset = row.checked_sub(top)?;
            (offset < height).then(|| start + usize::from(offset))
        })
    }

    pub fn page_rows(self, half: bool) -> isize {
        view::page_rows(self.flow_height, half)
    }

    pub fn position(self) -> String {
        view::position(
            usize::from(self.scroll),
            self.flow_lines,
            usize::from(self.flow_height),
        )
    }

    pub fn focus_scroll(self, line: usize, context: usize) -> u16 {
        if line >= self.flow_lines {
            return self.scroll;
        }
        link_scroll(
            self.scroll,
            line.saturating_add(context),
            self.flow_height,
            self.flow_lines,
        )
    }

    pub fn search_scroll(self, line: usize) -> u16 {
        if line >= self.flow_lines {
            self.scroll
        } else {
            self.clamp(line)
        }
    }
}

fn link_scroll(current: u16, line: usize, viewport: u16, total: usize) -> u16 {
    let height = usize::from(viewport.max(1));
    let maximum = total.saturating_sub(height).min(u16::MAX as usize);
    let start = usize::from(current).min(maximum);
    let line = line.min(total.saturating_sub(1));
    let next = if line < start {
        line
    } else if line >= start + height {
        line.saturating_add(1).saturating_sub(height)
    } else {
        start
    };
    next.min(maximum) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focusing_a_docked_link_never_scrolls_and_the_page_above_keeps_clear_of_the_dock() {
        let lines: Vec<String> = (0..100).map(|n| format!("row {n}")).collect();
        let mut page = Page {
            lines,
            ..Default::default()
        };
        page.dock = Some(99);
        assert_eq!(
            Viewport::new(&page, 24, 10).focus_scroll(99, 0),
            10,
            "the dock is always on screen"
        );
        // A link on the row just above the dock is scrolled to clear it: 23 rows are free.
        let free = Viewport::new(&page, 24, 0).focus_scroll(23, 0);
        assert!(
            free >= 1,
            "row 23 sits under the dock without scrolling: {free}"
        );
        assert_eq!(Viewport::new(&page, 24, 0).focus_scroll(5, 0), 0);
        page.dock = None;
        assert_eq!(
            Viewport::new(&page, 24, 0).focus_scroll(23, 0),
            0,
            "without a dock row 23 fits"
        );
    }
    #[test]
    fn link_focus_scroll_preserves_visible_context_and_moves_only_past_viewport_edges() {
        assert_eq!(link_scroll(0, 7, 24, 10), 0, "short page stays at top");
        assert_eq!(
            link_scroll(10, 15, 24, 100),
            10,
            "visible link retains context"
        );
        assert_eq!(
            link_scroll(10, 9, 24, 100),
            9,
            "previous link enters at top"
        );
        assert_eq!(
            link_scroll(10, 34, 24, 100),
            11,
            "next link enters at bottom"
        );
        assert_eq!(
            link_scroll(76, 0, 24, 100),
            0,
            "wrapped focus returns to top"
        );
        assert_eq!(
            link_scroll(100, 9, 24, 10),
            0,
            "shrunk page clamps old scroll"
        );
        assert_eq!(link_scroll(0, 99, 24, 100), 76, "last page stays filled");
        assert_eq!(link_scroll(u16::MAX, usize::MAX, 0, 0), 0);
        assert_eq!(link_scroll(0, usize::MAX, 1, usize::MAX), u16::MAX);
    }

    #[test]
    fn painted_rows_and_clicks_agree_even_after_resize_and_at_the_end() {
        for lines in 0..=32 {
            let mut page = Page {
                lines: vec![String::new(); lines],
                ..Page::default()
            };
            for dock in 0..=lines.min(8) {
                page.dock = (dock > 0).then_some(lines - dock);
                for height in 0..=24 {
                    for scroll in [0, 3, u16::MAX] {
                        let v = Viewport::new(&page, height, scroll);
                        let pinned = if dock * 2 <= height as usize { dock } else { 0 };
                        let first = (scroll as usize).min(lines.saturating_sub(height as usize));
                        let mut expected = vec![None; height as usize];
                        for line in first..(lines - pinned).min(first + height as usize - pinned) {
                            expected[line - first] = Some(line);
                        }
                        for i in 0..pinned {
                            expected[height as usize - pinned + i] = Some(lines - pinned + i);
                        }
                        for (row, line) in expected.into_iter().enumerate() {
                            assert_eq!(v.line_at(row as u16), line);
                        }
                        assert_eq!(v.line_at(height), None);
                    }
                }
            }
        }
    }

    #[test]
    fn paging_leaves_one_row_of_overlap_above_the_dock() {
        let page = Page {
            lines: vec![String::new(); 83],
            dock: Some(80),
            ..Page::default()
        };
        let v = Viewport::new(&page, 24, 0);
        assert_eq!(v.page_rows(false), 20);
        assert_eq!(v.page_rows(true), 10);
        assert_eq!(v.position(), "Top · 21/80");
        assert_eq!(v.search_scroll(79), 59);
        assert_eq!(v.search_scroll(80), 0);
    }
}
