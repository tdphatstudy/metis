//! Pure helpers for reading a page: scroll position, link focus, pointer hit
//! testing and the key reference. Nothing here touches the terminal, so the
//! behavior is covered by unit tests rather than only by PTY runs.
use crate::engine::Page;
use unicode_width::UnicodeWidthStr;

/// How many rows below its recorded line a link marker may have wrapped.
const MARKER_SLACK: usize = 3;
/// Longest label, in characters, drawn in reverse video after a marker.
const LABEL_CHARS: usize = 40;

/// Where the viewport sits in the page, for the status line: `Top`, `Bot`,
/// `All` or a percentage, followed by the last visible line and the total.
pub(super) fn position(scroll: usize, total: usize, height: usize) -> String {
    let height = height.max(1);
    if total <= height {
        return format!("All · {total} lines");
    }
    let scroll = scroll.min(total - 1);
    let last = (scroll + height).min(total);
    let place = if scroll == 0 {
        "Top".to_owned()
    } else if scroll + height >= total {
        "Bot".to_owned()
    } else {
        format!("{}%", scroll * 100 / (total - height))
    };
    format!("{place} · {last}/{total}")
}

/// The scroll offset after moving `delta` rows, never past the last line.
pub(super) fn scrolled(scroll: u16, delta: isize, total: usize) -> u16 {
    let last = total.saturating_sub(1).min(usize::from(u16::MAX));
    let next = (scroll as isize).saturating_add(delta);
    next.clamp(0, last as isize) as u16
}

/// The rows of one page for Page Down, Space and Ctrl+D (`half`).
pub(super) fn page_rows(viewport: u16, half: bool) -> isize {
    let rows = viewport.max(1) as isize;
    if half {
        (rows / 2).max(1)
    } else {
        (rows - 1).max(1)
    }
}

/// Byte range of a link's visible marker and label: `(line, start, end)`.
/// The engine writes `[N]` (or `[N: open form]`) where the link begins, on
/// the line recorded for the link or on one of the few below it when the
/// text wrapped first.
pub(super) fn marker(page: &Page, index: usize) -> Option<(usize, usize, usize)> {
    let link = page.links.get(index)?;
    let number = index + 1;
    let plain = format!("[{number}]");
    let form = format!("[{number}:");
    let last = (link.line + MARKER_SLACK).min(page.lines.len().saturating_sub(1));
    for line in link.line..=last {
        let text = page.lines.get(line)?;
        let Some(start) = text.find(&plain).or_else(|| text.find(&form)) else {
            continue;
        };
        let mut end = start + plain.len();
        if text[start..].starts_with(&form) {
            end = text[start..]
                .find(']')
                .map_or(text.len(), |at| start + at + 1);
        } else {
            let label: String = text[end..]
                .chars()
                .take_while(|c| !c.is_whitespace())
                .take(LABEL_CHARS)
                .collect();
            end += label.len();
        }
        return Some((line, start, end));
    }
    None
}

/// The link under a click at page row `line` and display column `column`.
/// A click right of a marker belongs to that marker's link until the next
/// marker starts; with no marker to the left the first one on the row wins.
pub(super) fn link_at(page: &Page, line: usize, column: usize) -> Option<usize> {
    let first = page
        .links
        .partition_point(|link| link.line + MARKER_SLACK < line);
    let mut best: Option<(usize, usize)> = None;
    let mut leftmost: Option<(usize, usize)> = None;
    for index in first..page.links.len() {
        if page.links[index].line > line {
            break;
        }
        let Some((row, start, _)) = marker(page, index) else {
            continue;
        };
        if row != line {
            continue;
        }
        let at = UnicodeWidthStr::width(&page.lines[row][..start]);
        if leftmost.is_none_or(|(_, old)| at < old) {
            leftmost = Some((index, at));
        }
        if at <= column && best.is_none_or(|(_, old)| at >= old) {
            best = Some((index, at));
        }
    }
    best.or(leftmost).map(|(index, _)| index)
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

/// Where a search starts from the current top row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Step {
    /// A new search: the row itself counts.
    Here,
    Next,
    Previous,
}
/// The row found, which of the matching rows it is (from 1) and how many rows match.
#[derive(Debug, PartialEq)]
pub(super) struct Hit {
    pub line: usize,
    pub ordinal: usize,
    pub total: usize,
}

/// The matching row for `step` relative to row `from`, wrapping around the page.
pub(super) fn find_line(lines: &[String], needle: &str, from: usize, step: Step) -> Option<Hit> {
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

/// Longest tab title, in cells, before it is cut with an ellipsis.
const TAB_CELLS: usize = 24;

/// One tab label placed on the strip: its tab index, first cell and text.
#[derive(Debug, PartialEq)]
pub(super) struct Slot {
    pub index: usize,
    pub start: usize,
    pub text: String,
}
/// The visible part of the tab strip. When tabs do not fit, a window around the
/// active tab is shown and `‹` / `›` mark the hidden sides.
#[derive(Debug, PartialEq)]
pub(super) struct Strip {
    pub slots: Vec<Slot>,
    pub more_left: bool,
    pub more_right: bool,
}

/// `text` cut to at most `max` cells, ending in `…` when something was dropped.
fn fit(text: &str, max: usize) -> String {
    if UnicodeWidthStr::width(text) <= max {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let width = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if used + width + 1 > max {
            break;
        }
        out.push(c);
        used += width;
    }
    out.push('…');
    out
}

/// Lay out `labels` in `width` cells with the active tab always visible.
pub(super) fn tab_strip(labels: &[String], active: usize, width: usize) -> Strip {
    let labels: Vec<String> = labels.iter().map(|l| fit(l, TAB_CELLS)).collect();
    let cells: Vec<usize> = labels
        .iter()
        .map(|l| UnicodeWidthStr::width(l.as_str()))
        .collect();
    let total = cells.iter().sum::<usize>() + labels.len().saturating_sub(1);
    let (mut low, mut high) = (0, labels.len().saturating_sub(1));
    if total > width && !labels.is_empty() {
        // Two cells per side are held back for a marker and its space.
        let room = width.saturating_sub(4);
        low = active.min(labels.len() - 1);
        high = low;
        let mut used = cells[low].min(room);
        loop {
            let right = (high + 1 < labels.len()).then(|| cells[high + 1] + 1);
            let left = (low > 0).then(|| cells[low - 1] + 1);
            match (right, left) {
                (Some(r), _) if used + r <= room => {
                    high += 1;
                    used += r;
                }
                (_, Some(l)) if used + l <= room => {
                    low -= 1;
                    used += l;
                }
                _ => break,
            }
        }
    }
    let more_left = low > 0;
    let more_right = high + 1 < labels.len();
    let mut column = if more_left { 2 } else { 0 };
    let budget = width.saturating_sub(column + if more_right { 2 } else { 0 });
    let mut slots = Vec::new();
    for index in low..=high.min(labels.len().saturating_sub(1)) {
        if labels.is_empty() {
            break;
        }
        // A single tab wider than the strip is cut again to what is left.
        let text = fit(
            &labels[index],
            budget
                .saturating_sub(column - if more_left { 2 } else { 0 })
                .max(1),
        );
        let cells = UnicodeWidthStr::width(text.as_str());
        slots.push(Slot {
            index,
            start: column,
            text,
        });
        column += cells + 1;
    }
    Strip {
        slots,
        more_left,
        more_right,
    }
}

/// The tab under display column `column`, if any.
pub(super) fn tab_at(strip: &Strip, column: usize) -> Option<usize> {
    strip.slots.iter().find_map(|slot| {
        let end = slot.start + UnicodeWidthStr::width(slot.text.as_str());
        (slot.start <= column && column < end).then_some(slot.index)
    })
}

/// A plain sentence for a failed connection, or `None` when the error is not one the reader can act
/// on (the raw text is then shown unchanged). Only the HTTP client's own "error sending request"
/// wrapper is translated, so messages that the browser itself wrote are never rewritten.
pub(super) fn explain(error: &str) -> Option<&'static str> {
    if !error.starts_with("error sending request") {
        return None;
    }
    let error = error.to_lowercase();
    Some(
        if error.contains("dns error")
            || error.contains("failed to lookup")
            || error.contains("name resolution")
        {
            "The server name could not be looked up. Check the address for typos."
        } else if error.contains("refused") {
            "The server refused the connection."
        } else if error.contains("certificate")
            || error.contains("tls")
            || error.contains("ssl")
            || error.contains("handshake")
        {
            "A secure connection could not be set up."
        } else if error.contains("timed out") || error.contains("timeout") {
            "The server took too long to answer."
        } else if error.contains("connect") || error.contains("unreachable") {
            "Could not connect to the server."
        } else {
            return None;
        },
    )
}
/// The page shown in place of a document that failed to load.
pub(super) fn load_failure(error: &str) -> String {
    match explain(error) {
        Some(plain) => format!(
            "Unable to load page: {plain}\n\nPress r to try again or Ctrl+L to change the address.\n\nDetails: {error}"
        ),
        None => format!("Unable to load page: {error}"),
    }
}

/// Rows at the bottom of the screen held by the page's pinned launcher (`Page::dock`). The dock
/// needs a viewport at least twice its height, so that the page above it stays readable.
pub(super) fn dock_rows(page: &Page, viewport: usize) -> usize {
    match page.dock {
        Some(start) if start < page.lines.len() => {
            let rows = page.lines.len() - start;
            if rows * 2 <= viewport {
                rows
            } else {
                0
            }
        }
        _ => 0,
    }
}

/// True when the page itself says its video player cannot run here ("Your browser can't play this
/// video", "update your browser"). Metis has no media pipeline for a page's own player, but `p`
/// and `t` hand the address to mpv, so the status line says so instead of leaving a message that
/// reads like a browser problem.
pub(super) fn player_refused(lines: &[String]) -> bool {
    const PHRASES: [&str; 6] = [
        "can't play this video",
        "cannot play this video",
        "can\u{2019}t play this video",
        "browser is not supported",
        "browser isn't supported",
        "update your browser",
    ];
    lines.iter().any(|line| {
        let line = line.to_lowercase();
        PHRASES.iter().any(|phrase| line.contains(phrase))
    })
}

/// True when the page lost a script or stylesheet to the Standard mode byte budget, so that
/// Expanded mode (a larger budget) could show more of it.
pub(super) fn needs_more_resources(warnings: &[String]) -> bool {
    warnings
        .iter()
        .any(|warning| warning.contains("exceeds byte limit") && warning.contains("mode: standard"))
}

/// Longest window title sent to the terminal, in characters.
const TITLE_CHARS: usize = 80;
/// What the terminal's title bar shows: the page title (or its address) and the product name.
/// The text is page-controlled and is written inside an escape sequence, so every control
/// character, and every character that reorders text, is dropped and the length is capped.
pub(super) fn window_title(title: &str, url: &str) -> String {
    let source = if title.trim().is_empty() { url } else { title };
    let clean: String = source
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(*c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(TITLE_CHARS)
        .collect();
    let clean = clean.trim();
    if clean.is_empty() {
        "Metis".into()
    } else {
        format!("{clean} - Metis")
    }
}

/// Keys that work on a page. Shown by `?` and F1.
pub(super) const HELP: &str = "\
Metis keys · Esc, q, ? or F1 closes · Up/Down scroll

Reading
  j/k Up/Down      scroll a line          Space PgDn   a page down
  PgUp             a page up              Ctrl+D/U     half a page
  g / Home         top                    G / End      bottom
  Left/Right       scroll sideways        / n N        find, next, previous
Links
  Tab / Shift+Tab  next / previous link   Enter        follow the link
  1-9, l           open a link by number  Mouse click  follow the link
  O                open the link in a new tab
  d / D            save link / page       p / t        play in mpv / here
Pages and tabs
  Ctrl+L or o      address or search      r            reload
  Alt+Left/Right   back / forward         H            home
  Ctrl+T / Ctrl+W  new / close tab        F6 / Shift+F6  next / previous tab
Tools
  b / B            add / list bookmarks   h or F4      history
  F7               downloads              i / v        images / videos
  f                forms                  F8           page diagnostics
  s or F2          settings               q or Ctrl+C  quit
  y                copy the address       E            reopen in Expanded
Mouse: wheel scrolls, a click follows a link or picks a tab. Hold Shift to
select text, or turn the mouse off in Settings.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dock_needs_a_viewport_with_room_for_the_page_above_it() {
        let mut docked = page(&["a", "b", "c", "d", "e", "f", "g", "Ask"], &[7]);
        assert_eq!(dock_rows(&docked, 24), 0, "no dock when the page has none");
        docked.dock = Some(7);
        assert_eq!(dock_rows(&docked, 24), 1);
        assert_eq!(
            dock_rows(&docked, 1),
            0,
            "a tiny screen keeps the page in flow"
        );
        docked.dock = Some(3);
        assert_eq!(dock_rows(&docked, 24), 5);
        assert_eq!(
            dock_rows(&docked, 9),
            0,
            "five rows of nine is too much to pin"
        );
        assert_eq!(dock_rows(&docked, 10), 5);
        docked.dock = Some(99);
        assert_eq!(dock_rows(&docked, 24), 0, "a stale row never panics");
    }

    #[test]
    fn a_player_refusal_message_is_recognised() {
        let lines = |text: &str| vec!["Title".to_string(), text.to_string()];
        assert!(player_refused(&lines(
            "Your browser can't play this video."
        )));
        assert!(player_refused(&lines(
            "Please UPDATE YOUR BROWSER to continue"
        )));
        assert!(!player_refused(&lines(
            "A tutorial on how to play this video game"
        )));
        assert!(!player_refused(&[]));
    }

    #[test]
    fn only_standard_budget_losses_suggest_expanded_mode() {
        let lost = "Subresource unavailable (script): Resource exceeds byte limit (remaining: 1580449 bytes; shared limit: 2000000 bytes; mode: standard)".to_string();
        assert!(needs_more_resources(std::slice::from_ref(&lost)));
        assert!(needs_more_resources(&[
            "External script unavailable or blocked".into(),
            lost
        ]));
        assert!(!needs_more_resources(&[
            "External script unavailable or blocked".into(),
            "HTTP 404".into()
        ]));
        assert!(!needs_more_resources(&[
            "Resource exceeds byte limit (mode: expanded)".into()
        ]));
        assert!(!needs_more_resources(&[]));
    }

    #[test]
    fn connection_failures_get_a_plain_sentence_and_nothing_else_is_rewritten() {
        let wrap = |cause: &str| {
            format!("error sending request for url (http://a.invalid/): client error (Connect): {cause}")
        };
        assert!(explain(&wrap(
            "dns error: failed to lookup address information: Name or service not known"
        ))
        .unwrap()
        .contains("looked up"));
        assert!(explain(&wrap(
            "dns error: failed to lookup address information: Temporary failure in name resolution"
        ))
        .unwrap()
        .contains("looked up"));
        assert!(explain(&wrap(
            "tcp connect error: Connection refused (os error 111)"
        ))
        .unwrap()
        .contains("refused"));
        assert!(explain(&wrap(
            "tcp connect error: Network is unreachable (os error 101)"
        ))
        .unwrap()
        .contains("Could not connect"));
        assert!(explain(&wrap("invalid peer certificate: UnknownIssuer"))
            .unwrap()
            .contains("secure"));
        assert!(explain(&wrap("operation timed out"))
            .unwrap()
            .contains("too long"));
        // Messages the browser wrote, and unknown causes, are shown as they are.
        for raw in [
            "Request timed out",
            "Resource exceeds byte limit",
            "HTTP 500",
            "Renderer closed IPC stream",
        ] {
            assert_eq!(explain(raw), None, "{raw}");
            assert_eq!(load_failure(raw), format!("Unable to load page: {raw}"));
        }
        assert_eq!(
            explain("error sending request for url (x): something odd"),
            None
        );
        let page = load_failure(&wrap(
            "tcp connect error: Connection refused (os error 111)",
        ));
        assert!(
            page.starts_with("Unable to load page: The server refused the connection."),
            "{page}"
        );
        assert!(
            page.contains("Press r to try again")
                && page.contains("Details: error sending request"),
            "{page}"
        );
    }

    #[test]
    fn window_titles_drop_anything_that_could_end_the_escape_sequence() {
        assert_eq!(window_title("Docs", "https://a.invalid/"), "Docs - Metis");
        assert_eq!(
            window_title("", "https://a.invalid/x"),
            "https://a.invalid/x - Metis"
        );
        assert_eq!(window_title("  ", ""), "Metis");
        // BEL and ESC end an OSC string; C1 ST and DEL are controls too.
        let hostile = "a\x07b\x1b]52;c;ZXZpbA==\x07c\u{9c}d\x7fe\nf";
        let title = window_title(hostile, "");
        assert!(title.chars().all(|c| !c.is_control()), "{title:?}");
        assert!(title.starts_with("ab]52;c;ZXZpbA==cdef"), "{title:?}");
        // Text that reorders the title bar is removed, ordinary Unicode is kept.
        assert_eq!(window_title("x\u{202e}gnp.exe", ""), "xgnp.exe - Metis");
        assert_eq!(
            window_title("Xin chào thế giới", ""),
            "Xin chào thế giới - Metis"
        );
        let long = window_title(&"a".repeat(500), "");
        assert_eq!(long.chars().count(), TITLE_CHARS + " - Metis".len());
    }
    use crate::engine::Link;

    fn link(line: usize) -> Link {
        Link {
            target: String::new(),
            line,
            form: None,
            node_id: None,
            click_only: false,
            download: None,
        }
    }
    fn page(lines: &[&str], links: &[usize]) -> Page {
        Page {
            lines: lines.iter().map(|s| (*s).to_owned()).collect(),
            links: links.iter().map(|line| link(*line)).collect(),
            ..Page::default()
        }
    }

    #[test]
    fn position_names_the_ends_and_a_percentage_between_them() {
        assert_eq!(position(0, 10, 20), "All · 10 lines");
        assert_eq!(position(0, 100, 20), "Top · 20/100");
        assert_eq!(position(40, 100, 20), "50% · 60/100");
        assert_eq!(position(80, 100, 20), "Bot · 100/100");
        // A scroll past the end still reads as the bottom (the browser also clamps it).
        assert_eq!(position(99, 100, 20), "Bot · 100/100");
        assert_eq!(position(5000, 100, 20), "Bot · 100/100");
        assert_eq!(position(0, 0, 0), "All · 0 lines");
    }

    #[test]
    fn scrolling_stays_inside_the_page() {
        assert_eq!(scrolled(0, -5, 100), 0);
        assert_eq!(scrolled(90, 20, 100), 99);
        assert_eq!(scrolled(10, 3, 100), 13);
        assert_eq!(scrolled(0, 5, 0), 0);
        assert_eq!(scrolled(u16::MAX, 10, 200_000), u16::MAX);
        assert_eq!(page_rows(24, false), 23);
        assert_eq!(page_rows(24, true), 12);
        assert_eq!(page_rows(0, false), 1);
        assert_eq!(page_rows(1, true), 1);
    }

    #[test]
    fn marker_covers_the_number_and_first_word_of_the_label() {
        let p = page(&["Read [1]docs now and [2]code"], &[0, 0]);
        assert_eq!(marker(&p, 0), Some((0, 5, 12)));
        assert_eq!(&p.lines[0][5..12], "[1]docs");
        assert_eq!(
            &p.lines[0][marker(&p, 1).unwrap().1..marker(&p, 1).unwrap().2],
            "[2]code"
        );
    }

    #[test]
    fn marker_follows_text_that_wrapped_and_ignores_other_numbers() {
        let p = page(&["intro [12] is not a link", "[2]second"], &[0, 0]);
        // Link 2's marker is on the next row, and `[12]` does not match `[1]`.
        assert_eq!(marker(&p, 1), Some((1, 0, 9)));
        assert_eq!(marker(&p, 0), None);
        let wrapped = page(&["a", "b", "c", "d", "[1]far"], &[0]);
        assert_eq!(marker(&wrapped, 0), None, "beyond the allowed wrap slack");
    }

    #[test]
    fn form_markers_end_at_the_bracket() {
        let p = page(&["[1: open form] Search"], &[0]);
        assert_eq!(marker(&p, 0), Some((0, 0, 14)));
    }

    #[test]
    fn unicode_labels_are_cut_on_character_boundaries() {
        let long = format!("[1]{}", "界".repeat(60));
        let p = page(&[&long], &[0]);
        let (_, start, end) = marker(&p, 0).unwrap();
        assert!(p.lines[0].is_char_boundary(end));
        assert_eq!(p.lines[0][start..end].chars().count(), 3 + LABEL_CHARS);
    }

    #[test]
    fn a_click_picks_the_link_whose_marker_is_left_of_it() {
        let p = page(&["[1]one and [2]two [3]three"], &[0, 0, 0]);
        assert_eq!(link_at(&p, 0, 0), Some(0));
        assert_eq!(link_at(&p, 0, 5), Some(0));
        assert_eq!(link_at(&p, 0, 12), Some(1));
        assert_eq!(link_at(&p, 0, 25), Some(2));
        assert_eq!(link_at(&p, 0, 200), Some(2));
        assert_eq!(link_at(&p, 3, 0), None);
    }

    #[test]
    fn a_click_left_of_every_marker_takes_the_first_and_wide_text_counts_cells() {
        let p = page(&["界界 [1]a", "plain"], &[0]);
        // Two wide characters and a space put the marker at column 5.
        assert_eq!(link_at(&p, 0, 1), Some(0));
        assert_eq!(link_at(&p, 0, 6), Some(0));
        assert_eq!(link_at(&p, 1, 0), None);
    }

    fn labels(n: usize) -> Vec<String> {
        (0..n)
            .map(|i| format!("{}: Tab title {i}", i + 1))
            .collect()
    }

    #[test]
    fn tabs_that_fit_are_all_shown_in_order() {
        let strip = tab_strip(&labels(3), 1, 80);
        assert!(!strip.more_left && !strip.more_right);
        assert_eq!(
            strip.slots.iter().map(|s| s.index).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert_eq!(strip.slots[0].start, 0);
        assert_eq!(strip.slots[1].start, strip.slots[0].text.len() + 1);
    }

    #[test]
    fn the_active_tab_stays_visible_when_tabs_overflow() {
        for width in [20, 30, 40, 60] {
            for active in [0, 3, 7, 9] {
                let strip = tab_strip(&labels(10), active, width);
                assert!(
                    strip.slots.iter().any(|s| s.index == active),
                    "{width} {active}"
                );
                let last = strip.slots.last().unwrap();
                let end = last.start + UnicodeWidthStr::width(last.text.as_str());
                assert!(
                    end + if strip.more_right { 2 } else { 0 } <= width,
                    "{width} {active}"
                );
                assert_eq!(strip.more_left, strip.slots[0].index > 0);
                assert_eq!(strip.more_right, last.index < 9);
            }
        }
    }

    #[test]
    fn long_and_wide_titles_are_cut_with_an_ellipsis() {
        let long = vec![format!("1: {}", "界".repeat(40))];
        let strip = tab_strip(&long, 0, 80);
        let text = &strip.slots[0].text;
        assert!(text.ends_with('…') && UnicodeWidthStr::width(text.as_str()) <= TAB_CELLS);
        let tiny = tab_strip(&long, 0, 6);
        assert!(UnicodeWidthStr::width(tiny.slots[0].text.as_str()) <= 6);
        assert_eq!(tab_strip(&[], 0, 40).slots.len(), 0);
    }

    #[test]
    fn a_click_maps_to_the_tab_drawn_under_it() {
        let strip = tab_strip(&labels(3), 0, 80);
        let second = &strip.slots[1];
        assert_eq!(tab_at(&strip, 0), Some(0));
        assert_eq!(tab_at(&strip, second.start), Some(1));
        assert_eq!(
            tab_at(&strip, second.start - 1),
            None,
            "the gap between tabs"
        );
        assert_eq!(tab_at(&strip, 200), None);
        let narrow = tab_strip(&labels(10), 9, 30);
        let shown = narrow.slots.last().unwrap();
        assert_eq!(tab_at(&narrow, shown.start), Some(9));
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

    #[test]
    fn help_lists_every_key_this_module_promises() {
        for key in ["Ctrl+D/U", "Space", "Mouse click", "F1", "H ", "Shift"] {
            assert!(HELP.contains(key), "{key}");
        }
        assert!(
            HELP.lines().count() <= 24,
            "help must fit a 24 row terminal"
        );
        assert!(HELP.lines().all(|line| line.chars().count() <= 78));
    }
}
