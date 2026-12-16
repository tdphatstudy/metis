//! Shared bounded text input for terminal keys and bracketed paste.
use unicode_segmentation::UnicodeSegmentation;
pub fn backspace(value: &mut String) {
    if let Some((start, _)) = value.grapheme_indices(true).next_back() {
        value.truncate(start);
    }
}
pub fn append(value: &mut String, text: &str, limit: usize) {
    // Input fields are single-line; paste never turns newline/escape into commands.
    for cluster in text.graphemes(true) {
        let safe: String = cluster
            .chars()
            .filter_map(|c| {
                if c.is_whitespace() {
                    Some(' ')
                } else if c.is_control() {
                    None
                } else {
                    Some(c)
                }
            })
            .collect();
        if value.len().saturating_add(safe.len()) > limit {
            break;
        }
        value.push_str(&safe);
    }
}
pub fn tail(value: &str, cells: usize) -> &str {
    let mut used = 0;
    let mut start = value.len();
    for (index, cluster) in value.grapheme_indices(true).rev() {
        let width = unicode_width::UnicodeWidthStr::width(cluster);
        if used + width > cells {
            break;
        }
        used += width;
        start = index;
    }
    &value[start..]
}

/// Editing with a caret. `after` is how many bytes of `value` lie after the caret, so that
/// typing leaves it where it is and a caret at the end is zero. It must sit on a cluster
/// boundary; every function here keeps it there and clamps a stale value.
fn caret(value: &str, after: usize) -> usize {
    let mut at = value.len().saturating_sub(after);
    while !value.is_char_boundary(at) {
        at -= 1;
    }
    value
        .grapheme_indices(true)
        .map(|(index, _)| index)
        .chain(std::iter::once(value.len()))
        .take_while(|index| *index <= at)
        .last()
        .unwrap_or(0)
}
/// Insert safe text at the caret, within `limit` bytes.
pub fn insert(value: &mut String, after: usize, text: &str) -> usize {
    let at = caret(value, after);
    let tail = value.split_off(at);
    append(value, text, 8192usize.saturating_sub(tail.len()));
    let kept = tail.len();
    value.push_str(&tail);
    kept
}
/// Remove the cluster before the caret.
pub fn backspace_at(value: &mut String, after: usize) -> usize {
    let at = caret(value, after);
    let tail = value.split_off(at);
    backspace(value);
    let kept = tail.len();
    value.push_str(&tail);
    kept
}
/// Remove the cluster after the caret.
pub fn delete_at(value: &mut String, after: usize) -> usize {
    let at = caret(value, after);
    if let Some(cluster) = value[at..].graphemes(true).next() {
        let end = at + cluster.len();
        value.replace_range(at..end, "");
    }
    value.len() - at
}
pub fn left(value: &str, after: usize) -> usize {
    let at = caret(value, after);
    value[..at]
        .grapheme_indices(true)
        .next_back()
        .map_or(value.len() - at, |(index, _)| value.len() - index)
}
pub fn right(value: &str, after: usize) -> usize {
    let at = caret(value, after);
    value[at..]
        .graphemes(true)
        .next()
        .map_or(value.len() - at, |cluster| value.len() - at - cluster.len())
}
/// The part of `value` to draw in `cells` columns and the column of the caret inside it: the
/// start slides right only as far as needed to keep the caret in view.
pub fn window(value: &str, after: usize, cells: usize) -> (&str, usize) {
    let at = caret(value, after);
    let shown = tail(&value[..at], cells.saturating_sub(1));
    let start = at - shown.len();
    (
        &value[start..],
        unicode_width::UnicodeWidthStr::width(shown),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deletes_whole_clusters_and_bounds_safe_paste() {
        assert_eq!(tail("abc日本語", 4), "本語");
        assert_eq!(tail("abc👨‍👩‍👧‍👦", 2), "👨‍👩‍👧‍👦");
        let mut s = "Việt e\u{301}👨‍👩‍👧‍👦🇻🇳".to_string();
        for expected in ["Việt e\u{301}👨‍👩‍👧‍👦", "Việt e\u{301}", "Việt "] {
            backspace(&mut s);
            assert_eq!(s, expected);
        }
        s.clear();
        append(&mut s, "abc\n\x1b\x07Việt", 10);
        assert_eq!(s, "abc Việt");
        s.clear();
        append(&mut s, "e\u{301}", 2);
        assert!(s.is_empty());
        append(&mut s, "x", 2);
        backspace(&mut s);
        backspace(&mut s);
        assert!(s.is_empty());
    }

    #[test]
    fn a_caret_edits_in_the_middle_by_whole_clusters() {
        let mut s = "ab日e\u{301}d".to_string();
        let mut after = 0;
        // Left over d, then é (two scalars, one cluster).
        after = left(&s, after);
        assert_eq!(&s[s.len() - after..], "d");
        after = left(&s, after);
        assert_eq!(&s[s.len() - after..], "e\u{301}d");
        after = insert(&mut s, after, "X\x1b");
        assert_eq!(s, "ab日Xe\u{301}d");
        after = backspace_at(&mut s, after);
        assert_eq!(s, "ab日e\u{301}d");
        after = delete_at(&mut s, after);
        assert_eq!(s, "ab日d");
        assert_eq!(after, 1);
        // Left stops at the start, Right at the end.
        for _ in 0..10 {
            after = left(&s, after);
        }
        assert_eq!(after, s.len());
        assert_eq!(delete_at(&mut s, after), 5);
        assert_eq!(s, "b日d");
        let length = s.len();
        assert_eq!(backspace_at(&mut s, length), length);
        assert_eq!(s, "b日d");
        for _ in 0..10 {
            after = right(&s, after);
        }
        assert_eq!(after, 0);
        // A stale value past the start or inside a character is clamped, never a panic.
        let mut t = "日本".to_string();
        // Inside a character the caret moves back to the cluster before it.
        assert_eq!(insert(&mut t, 4, "x"), 6);
        assert_eq!(t, "x日本");
        let length = t.len();
        assert_eq!(backspace_at(&mut t, 999), length);
        assert_eq!(t, "x日本");
    }
    #[test]
    fn the_window_keeps_the_caret_in_view() {
        assert_eq!(window("abcdef", 0, 4), ("def", 3));
        assert_eq!(window("abcdef", 3, 4), ("abcdef", 3));
        assert_eq!(window("abcdefghij", 5, 4), ("cdefghij", 3));
        assert_eq!(window("日本語", 0, 5), ("本語", 4));
        assert_eq!(window("", 0, 5), ("", 0));
    }
}
