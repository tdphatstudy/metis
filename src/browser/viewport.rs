//! One mapping from document lines to terminal rows for drawing, paging and clicks.
use super::{view, Page};

/// Rows of the document on consecutive rows of the screen.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Region {
    /// First screen row, counted from the top of the page area.
    pub top: u16,
    pub height: u16,
    /// First document line.
    pub start: usize,
    /// Where a window over the page has its columns: on screen, in the document, and how many.
    pub window: Option<(u16, usize, u16)>,
}

/// What scrolls: the page, or the window that is open over it.
#[derive(Clone, Copy, Default)]
pub(super) struct Viewport {
    pub scroll: u16,
    /// First document line of what scrolls.
    base: usize,
    flow_lines: usize,
    flow_height: u16,
    top: u16,
    dock: Region,
    /// The page under an open window.
    behind: Region,
    window: Option<(u16, usize, u16)>,
}

impl Viewport {
    pub fn new(page: &Page, height: u16, scroll: u16) -> Self {
        let dock = view::dock_rows(page, usize::from(height)) as u16;
        let flow_lines = page.lines.len() - usize::from(dock);
        let flow_height = height - dock;
        let mut viewport = Self {
            flow_lines,
            flow_height,
            dock: Region {
                top: flow_height,
                height: dock,
                start: flow_lines,
                window: None,
            },
            ..Self::default()
        };
        viewport.scroll = viewport.clamp(usize::from(scroll));
        viewport
    }
    /// The open window of a page, scrolled by itself, over the page as it was left.
    pub fn over(page: &Page, (width, height): (u16, u16), scroll: u16, left_at: u16) -> Self {
        let mut under = Self::new(page, height, 0);
        let Some(popup) = &page.popup else {
            return Self::new(page, height, scroll);
        };
        under.flow_lines = popup.line;
        under.scroll = under.clamp(usize::from(left_at));
        let rows = popup.height.min(usize::from(under.flow_height)) as u16;
        let columns = popup.width.min(usize::from(width)) as u16;
        let column = popup.column.min(usize::from(width - columns)) as u16;
        let mut viewport = Self {
            base: popup.line,
            flow_lines: popup.height,
            flow_height: rows,
            top: (under.flow_height - rows) / 2,
            dock: under.dock,
            behind: under.regions()[0],
            window: Some((column, popup.column, columns)),
            ..Self::default()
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

    /// From back to front. A short page leaves an unpainted, unclickable gap before a pinned
    /// dock.
    pub fn regions(self) -> [Region; 3] {
        let start = usize::from(self.scroll);
        let visible = (self.flow_lines - start).min(usize::from(self.flow_height));
        let flow = Region {
            top: self.top,
            height: visible as u16,
            start: self.base + start,
            window: self.window,
        };
        if self.window.is_some() {
            [self.behind, self.dock, flow]
        } else {
            [flow, self.dock, Region::default()]
        }
    }

    /// The document line and column under a cell. Under an open window nothing reacts.
    pub fn hit(self, row: u16, column: u16) -> Option<(usize, usize)> {
        self.regions().into_iter().rev().find_map(|region| {
            let offset = row
                .checked_sub(region.top)
                .filter(|offset| *offset < region.height)?;
            let line = region.start + usize::from(offset);
            match (region.window, self.window) {
                (Some((left, from, width)), _) => {
                    let across = column.checked_sub(left).filter(|across| *across < width)?;
                    Some((line, from + usize::from(across)))
                }
                (None, Some(_)) => None,
                (None, None) => Some((line, usize::from(column))),
            }
        })
    }
    /// The document lines the reader can act on.
    pub fn holds(self, line: usize) -> bool {
        self.window.is_none() || (self.base..self.base + self.flow_lines).contains(&line)
    }

    #[cfg(test)]
    pub fn line_at(self, row: u16) -> Option<usize> {
        self.hit(row, 0).map(|(line, _)| line)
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
        match line.checked_sub(self.base) {
            Some(line) if line < self.flow_lines => link_scroll(
                self.scroll,
                line.saturating_add(context),
                self.flow_height,
                self.flow_lines,
            ),
            _ => self.scroll,
        }
    }

    pub fn search_scroll(self, line: usize) -> u16 {
        match line.checked_sub(self.base) {
            Some(line) if line < self.flow_lines => self.clamp(line),
            _ => self.scroll,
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
    fn an_open_window_scrolls_alone_and_takes_every_click() {
        let page = Page {
            lines: vec![String::new(); 130],
            popup: Some(crate::engine::Popup {
                line: 100,
                height: 30,
                column: 20,
                width: 40,
            }),
            ..Page::default()
        };
        let v = Viewport::over(&page, (80, 20), 5, 50);
        let [behind, _, window] = v.regions();
        assert_eq!((behind.top, behind.height, behind.start), (0, 20, 50));
        assert_eq!((window.top, window.height, window.start), (0, 20, 105));
        assert_eq!(v.hit(0, 25), Some((105, 25)));
        assert_eq!(v.hit(0, 5), None, "the page under it does not react");
        assert_eq!(v.focus_scroll(129, 0), 10);
        assert_eq!(v.focus_scroll(3, 0), 5, "a line of the page moves nothing");
        assert!(v.holds(100) && !v.holds(99));
        // Small ones are centred; a narrow screen keeps them on it.
        let mut small = page.clone();
        small.popup.as_mut().unwrap().height = 6;
        let v = Viewport::over(&small, (30, 20), 9, 0);
        assert_eq!((v.scroll, v.regions()[2].top), (0, 7));
        assert_eq!(v.regions()[2].window, Some((0, 20, 30)));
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
