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
}
