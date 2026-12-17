//! A match is a document line. Multiple matches can share a scroll offset.
use super::{Tab, Viewport};

#[derive(Default)]
pub(super) struct Search {
    pub query: String,
    current: Option<usize>,
}

impl Search {
    pub fn reset_cursor(&mut self) {
        self.current = None;
    }
}

impl Tab {
    pub(super) fn find(&mut self, viewport: Viewport, step: Step, status: &mut String) {
        let search = &mut self.search;
        if step == Step::Here {
            search.reset_cursor();
        }
        if search.query.is_empty() {
            return;
        }
        // Resume from the last hit unless the user scrolled away or the page changed.
        let from = search
            .current
            .filter(|&line| {
                viewport.search_scroll(line) == viewport.scroll
                    && self
                        .page
                        .lines
                        .get(line)
                        .is_some_and(|text| !matches(text, &search.query).is_empty())
            })
            .unwrap_or(usize::from(viewport.scroll));
        let hit = find_line(&self.page.lines, &search.query, from, step);
        search.current = hit.as_ref().map(|hit| hit.line);
        *status = match hit {
            Some(hit) => {
                self.scroll = viewport.search_scroll(hit.line);
                format!("Found: {} ({} of {})", search.query, hit.ordinal, hit.total)
            }
            None => format!("No match: {}", search.query),
        };
    }
}

/// Byte ranges of every occurrence of `needle` in `text`, ignoring case. Both sides are
/// compared as lowercase characters, so a range always lies on character boundaries of
/// `text` even where lowercasing changes a character's length.
pub(super) fn matches(text: &str, needle: &str) -> Vec<(usize, usize)> {
    let wanted: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let folded: Vec<(usize, usize, char)> = text
        .char_indices()
        .flat_map(|(at, c)| c.to_lowercase().map(move |l| (at, at + c.len_utf8(), l)))
        .collect();
    let mut found = Vec::new();
    let mut index = 0;
    while index + wanted.len() <= folded.len() {
        if folded[index..index + wanted.len()]
            .iter()
            .map(|f| f.2)
            .eq(wanted.iter().copied())
        {
            found.push((folded[index].0, folded[index + wanted.len() - 1].1));
            index += wanted.len();
        } else {
            index += 1;
        }
    }
    found
}

/// Direction relative to the cursor or the top of the viewport.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Step {
    /// A new search: the row itself counts.
    Here,
    Next,
    Previous,
}
/// The row found, which of the matching rows it is (from 1) and how many rows match.
#[derive(Debug, PartialEq)]
struct Hit {
    pub line: usize,
    pub ordinal: usize,
    pub total: usize,
}

/// The matching row for `step` relative to row `from`, wrapping around the page.
fn find_line(lines: &[String], needle: &str, from: usize, step: Step) -> Option<Hit> {
    let rows: Vec<usize> = (0..lines.len())
        .filter(|&row| !matches(&lines[row], needle).is_empty())
        .collect();
    let position = match step {
        Step::Here => rows.iter().position(|&row| row >= from).unwrap_or(0),
        Step::Next => rows.iter().position(|&row| row > from).unwrap_or(0),
        Step::Previous => rows
            .iter()
            .rposition(|&row| row < from)
            .unwrap_or(rows.len().checked_sub(1)?),
    };
    let line = *rows.get(position)?;
    Some(Hit {
        line,
        ordinal: position + 1,
        total: rows.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_moves_on_a_short_page_and_resets_for_a_new_search() {
        let mut tab = Tab::home(1, "test");
        tab.page = super::super::message("Alpha\nbeta\nALPHA");
        let mut status = String::new();
        tab.search.query = "alpha".into();
        for (step, expected) in [
            (Step::Here, 0),
            (Step::Next, 2),
            (Step::Next, 0),
            (Step::Previous, 2),
            (Step::Here, 0),
        ] {
            tab.find(Viewport::new(&tab.page, 24, tab.scroll), step, &mut status);
            assert_eq!(tab.search.current, Some(expected));
            assert_eq!(tab.scroll, 0);
        }
        tab.search.query = "missing".into();
        tab.find(Viewport::new(&tab.page, 24, 0), Step::Here, &mut status);
        assert!(status.contains("No match"));
        assert_eq!(tab.search.current, None);
    }

    #[test]
    fn hits_at_the_end_share_an_offset_and_manual_scrolling_changes_the_origin() {
        let mut tab = Tab::home(1, "test");
        tab.page = super::super::message("hit\nhit\n...\nhit\nhit\nhit");
        tab.search.query = "hit".into();
        let mut status = String::new();
        tab.scroll = 3;
        for (step, line) in [
            (Step::Here, 3),
            (Step::Next, 4),
            (Step::Next, 5),
            (Step::Previous, 4),
        ] {
            tab.find(Viewport::new(&tab.page, 3, tab.scroll), step, &mut status);
            assert_eq!(tab.search.current, Some(line));
            assert_eq!(tab.scroll, 3);
        }
        tab.scroll = 0;
        tab.find(Viewport::new(&tab.page, 3, 0), Step::Next, &mut status);
        assert_eq!(tab.search.current, Some(1));
        tab.accept(tab.generation, Ok(super::super::message("hit\nhit")));
        assert_eq!(tab.search.current, None);
    }

    #[test]
    fn matches_ignore_case_and_stay_on_character_boundaries() {
        assert_eq!(matches("Alpha beta ALPHA", "alpha"), [(0, 5), (11, 16)]);
        assert_eq!(
            matches("aaaa", "aa"),
            [(0, 2), (2, 4)],
            "matches do not overlap"
        );
        assert_eq!(matches("Xin chào THẾ giới", "thế"), [(10, 15)]);
        assert!(matches("abc", "").is_empty());
        assert!(matches("abc", "abcd").is_empty());
        // `İ` lowercases to two characters; the range must still cover only that character.
        let text = "xİy";
        let found = matches(text, "y");
        assert_eq!(found.len(), 1);
        assert_eq!(&text[found[0].0..found[0].1], "y");
        for (a, b) in matches("界界 Ωmega Ω", "ω") {
            assert!("界界 Ωmega Ω".is_char_boundary(a) && "界界 Ωmega Ω".is_char_boundary(b));
        }
    }

    #[test]
    fn searching_steps_through_matching_rows_and_wraps_both_ways() {
        let rows: Vec<String> = ["a one", "b", "c ONE", "d", "e one"]
            .iter()
            .map(|s| (*s).into())
            .collect();
        let hit =
            |from, step| find_line(&rows, "one", from, step).map(|h| (h.line, h.ordinal, h.total));
        assert_eq!(hit(0, Step::Here), Some((0, 1, 3)));
        assert_eq!(hit(1, Step::Here), Some((2, 2, 3)));
        assert_eq!(hit(2, Step::Here), Some((2, 2, 3)));
        assert_eq!(hit(2, Step::Next), Some((4, 3, 3)));
        assert_eq!(hit(4, Step::Next), Some((0, 1, 3)), "wraps to the first");
        assert_eq!(hit(2, Step::Previous), Some((0, 1, 3)));
        assert_eq!(hit(0, Step::Previous), Some((4, 3, 3)), "wraps to the last");
        assert_eq!(hit(4, Step::Here), Some((4, 3, 3)));
        assert_eq!(hit(9, Step::Here), Some((0, 1, 3)), "past the end wraps");
        assert_eq!(find_line(&rows, "zzz", 0, Step::Next), None);
        assert_eq!(find_line(&[], "x", 0, Step::Previous), None);
    }
}
