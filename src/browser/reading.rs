//! Reading actions use rendered rows. They never parse markup or run page code.
use super::{Tab, Viewport};

/// Bound both the raw string and its base64 terminal escape. In particular,
/// never emit a partial UTF-8 character when the last line is very long.
const MAX_COPY_BYTES: usize = 48 * 1024;

fn page_text(lines: &[String]) -> (String, bool) {
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            if out.len() == MAX_COPY_BYTES {
                return (out, true);
            }
            out.push('\n');
        }
        let text = line.trim_end();
        let available = MAX_COPY_BYTES - out.len();
        if text.len() > available {
            out.push_str(&text[..text.floor_char_boundary(available)]);
            return (out, true);
        }
        out.push_str(text);
    }
    (out, false)
}

impl Tab {
    pub(super) fn change_reading_view(&mut self, reader: bool) {
        self.close_popup();
        if reader {
            self.full_view = Some((self.scroll, self.horizontal, self.link));
            (self.scroll, self.horizontal, self.link) = (0, 0, 0);
        } else {
            (self.scroll, self.horizontal, self.link) = self.full_view.take().unwrap_or_default();
        }
        self.heading = None;
        self.search.reset_cursor();
    }

    pub(super) fn copy_page(&self) -> &'static str {
        let (text, clipped) = page_text(&self.page.lines);
        if text.trim().is_empty() {
            return "No page text to copy.";
        }
        crate::terminal::copy(&text);
        if clipped {
            "Sent the first 48 KiB of page text to the terminal clipboard."
        } else {
            "Sent page text to the terminal clipboard."
        }
    }

    pub(super) fn jump_heading(&mut self, view: Viewport, next: bool) -> String {
        let headings = &self.page.headings;
        if headings.is_empty() {
            return "No headings on this page.".into();
        }
        // Several headings near the bottom can share a physical scroll
        // offset. Resume at the logical target until the user scrolls away.
        let from = self
            .heading
            .filter(|&row| {
                view.search_scroll(row) == view.scroll && headings.binary_search(&row).is_ok()
            })
            .unwrap_or(usize::from(view.scroll));
        let index = if next {
            headings.partition_point(|&row| row <= from) % headings.len()
        } else {
            headings
                .partition_point(|&row| row < from)
                .checked_sub(1)
                .unwrap_or(headings.len() - 1)
        };
        let row = headings[index];
        self.heading = Some(row);
        self.scroll = view.search_scroll(row);
        self.horizontal = 0;
        self.search.reset_cursor();
        if let Some(link) = self.page.links.iter().position(|link| link.line == row) {
            self.link = link;
        }
        let label: String = self.page.lines[row].trim().chars().take(100).collect();
        format!("Heading {}/{}  {label}", index + 1, headings.len())
    }
}

impl Tab {
    /// Write the page text and its link list to a new Markdown file in `directory`.
    pub(super) fn save_markdown(
        &self,
        directory: &std::path::Path,
    ) -> anyhow::Result<std::path::PathBuf> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let stem: String = self
            .page
            .title
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-")
            .chars()
            .take(60)
            .collect();
        let stem = if stem.is_empty() { "page" } else { &stem };
        std::fs::create_dir_all(directory)?;
        for n in 0..1000 {
            let name = match n {
                0 => format!("{stem}.md"),
                n => format!("{stem}-{n}.md"),
            };
            let path = directory.join(name);
            // Never overwrite: an existing file picks the next number.
            let mut file = match std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(file) => file,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            };
            writeln!(file, "# {}\n", crate::clean(&self.page.title))?;
            writeln!(file, "<{}>\n", self.url)?;
            writeln!(file, "```text\n{}\n```\n", crate::clean(&self.page.text()))?;
            for (index, link) in self.page.links.iter().enumerate() {
                if let (None, Ok(url)) = (link.form, self.link_url(&link.target)) {
                    writeln!(file, "- [{}] <{url}>", index + 1)?;
                }
            }
            return Ok(path);
        }
        anyhow::bail!("Too many files with this name")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_share_a_scroll_offset_and_manual_scroll_changes_the_origin() {
        let mut tab = Tab::default();
        tab.page.lines = (0..10).map(|i| format!("Section {i}")).collect();
        tab.page.headings = vec![1, 7, 9];
        for (forward, expected, scroll) in [
            (true, 1, 1),
            (true, 7, 5),
            (true, 9, 5),
            (false, 7, 5),
            (false, 1, 1),
            (false, 9, 5),
        ] {
            let view = Viewport::new(&tab.page, 5, tab.scroll);
            let status = tab.jump_heading(view, forward);
            assert!(status.ends_with(&format!("Section {expected}")), "{status}");
            assert_eq!(tab.scroll, scroll);
        }
        tab.scroll = 0;
        let view = Viewport::new(&tab.page, 5, tab.scroll);
        assert!(tab.jump_heading(view, true).ends_with("Section 1"));
        tab.page.headings.clear();
        assert!(tab.jump_heading(view, true).starts_with("No headings"));
    }

    #[test]
    fn page_copy_preserves_indentation_but_bounds_the_terminal_payload() {
        assert_eq!(
            page_text(&["  Code  ".into(), "".into(), "Bài học".into()]),
            ("  Code\n\nBài học".into(), false)
        );
        let (text, cut) = page_text(&["x".repeat(MAX_COPY_BYTES - 2), "界".into()]);
        assert!(cut);
        assert_eq!(text.len(), MAX_COPY_BYTES - 1);
        assert!(text.ends_with('\n'));
    }
}
