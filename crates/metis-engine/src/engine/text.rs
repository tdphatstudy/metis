use super::*;

impl Layout {
    pub(super) fn push(&mut self, c: char) -> Result<()> {
        let start = self.line.len();
        self.line.push(c);
        if !c.is_whitespace() {
            self.visible_glyphs += 1;
        }
        self.record_style(start)
    }
    pub(super) fn record_style(&mut self, start: usize) -> Result<()> {
        if self.style != TextStyle::default() {
            let end = self.line.len();
            let line = self.page.lines.len();
            if let Some(last) = self
                .page
                .runs
                .last_mut()
                .filter(|r| r.line == line && r.end == start && r.style == self.style)
            {
                last.end = end;
            } else {
                if self.page.runs.len() >= 100_000 {
                    bail!("Style complexity limit exceeded");
                }
                self.page.runs.push(TextRun {
                    line,
                    start,
                    end,
                    style: self.style.clone(),
                });
            }
        }
        Ok(())
    }
    pub(super) fn paint_grapheme(&mut self, grapheme: &str) -> Result<()> {
        if self.painting {
            for c in grapheme.chars() {
                self.push(c)?;
            }
        } else {
            // Reserve the grapheme's terminal cells without exposing its text.
            // Replacing words before wrapping would collapse hidden whitespace.
            for _ in 0..UnicodeWidthStr::width(grapheme) {
                self.push(' ')?;
            }
        }
        Ok(())
    }
    pub(super) fn set_paint(&mut self, style: &crate::css::Style) {
        self.painting = !style.invisible;
        self.style = if self.painting {
            TextStyle {
                color: style.color.clone(),
                background: style.background.clone(),
                bold: style.bold,
                italic: style.italic,
                underline: style.underline,
                strike: style.strike,
            }
        } else {
            TextStyle::default()
        };
    }
    pub(super) fn indent(&mut self) -> Result<()> {
        if self.line.is_empty() {
            if !self.floats.is_empty() {
                self.skip_narrow_rows()?;
            }
            let left = self.line_left();
            for _ in 0..left {
                self.push(' ')?;
            }
            self.cells = left;
        }
        Ok(())
    }
    pub(super) fn blank(&mut self, n: usize) -> Result<()> {
        self.boundary()?;
        let existing = self
            .page
            .lines
            .iter()
            .rev()
            .take_while(|s| s.is_empty())
            .count();
        for _ in existing..n {
            self.flush()?;
        }
        Ok(())
    }
    pub(super) fn flush(&mut self) -> Result<()> {
        if self.page.lines.len() >= MAX_LINES {
            bail!("Page exceeds line limit");
        }
        if self.align != 0 && !self.line.is_empty() {
            self.align_line();
        }
        self.page.lines.push(std::mem::take(&mut self.line));
        self.cells = 0;
        self.space = false;
        Ok(())
    }
    /// `text-align`: move a finished line, with its colours, to the middle or the end of its box.
    #[inline(never)]
    fn align_line(&mut self) {
        let text = self.line.trim_start_matches(' ');
        // Lines cut from preformatted text or made of cells already fill their box.
        let used = UnicodeWidthStr::width(text.trim_end());
        let left = self.line_left();
        let spare = self.line_right().saturating_sub(left + used);
        let indent = self.line.len() - text.len();
        if used == 0 || spare == 0 || indent != left {
            return;
        }
        let shift = if self.align == 1 { spare / 2 } else { spare };
        self.line.insert_str(0, &" ".repeat(shift));
        let row = self.page.lines.len();
        for run in (self.page.runs.iter_mut().rev()).take_while(|run| run.line == row) {
            run.start += shift;
            run.end += shift;
        }
    }
    /// Kept out of `walk` so deep documents do not pay for it in stack per level.
    #[inline(never)]
    pub(super) fn paint_control(&mut self, node: NodeRef<'_, Node>) -> Result<()> {
        let Some(element) = ElementRef::wrap(node) else {
            return Ok(());
        };
        let el = element.value();
        if el.name() == "select" {
            return self.normal(&format!("[{} ▾]", select_text(element)));
        }
        let kind = el.attr("type").unwrap_or("text").to_ascii_lowercase();
        if kind == "hidden" {
            return Ok(());
        }

        if let Some(name) = menu_toggle_name(element) {
            // Unchecked is the resting state; an open menu still shows its mark.
            let mark = if el.attr("checked").is_some() {
                "[x]"
            } else {
                ""
            };
            let name = name.chars().take(160).collect::<String>();
            return self.normal(&format!("{mark}{}", safe_text(&name)));
        }

        let value = el.attr("value").unwrap_or("");
        let display = match kind.as_str() {
            "password" => "••••••••",
            "checkbox" | "radio" => {
                if el.attr("checked").is_some() {
                    "x"
                } else {
                    " "
                }
            }
            "submit" | "button" | "reset" => {
                if value.is_empty() {
                    "Submit"
                } else {
                    value
                }
            }
            _ => {
                if value.is_empty() {
                    el.attr("placeholder")
                        .or_else(|| el.attr("aria-label"))
                        .unwrap_or("____________")
                } else {
                    value
                }
            }
        };
        self.normal(&format!("[{display}]"))?;
        Ok(())
    }
    /// A label should join a bare action marker even if its first child is a block.
    pub(super) fn marker_only_line(&self) -> bool {
        let line = self.line.trim();
        !line.is_empty()
            && line.split_whitespace().enumerate().all(|(at, token)| {
                at == 0
                    && self.item_row.as_ref().is_some_and(|(row, marker)| {
                        *row == self.page.lines.len() && marker == token
                    })
                    || action_marker(token)
            })
    }
    pub(super) fn boundary(&mut self) -> Result<()> {
        if !self.line.is_empty() {
            self.flush()?;
        }
        self.space = false;
        Ok(())
    }
    pub(super) fn normal(&mut self, text: &str) -> Result<()> {
        self.flow(text, false)
    }
    pub(super) fn flow(&mut self, text: &str, preserve_lines: bool) -> Result<()> {
        // Tokenize without losing whitespace boundaries between DOM text nodes.
        let mut word = String::new();
        for c in text.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                if !word.is_empty() {
                    self.word(&word)?;
                    word.clear();
                }
                if preserve_lines && c == '\n' {
                    self.kept_row()?;
                } else {
                    self.space = true;
                }
            } else if !c.is_control() {
                word.push(c);
            }
        }
        if !word.is_empty() {
            self.word(&word)?;
        }
        Ok(())
    }
    pub(super) fn word(&mut self, word: &str) -> Result<()> {
        self.indent()?;
        let width = UnicodeWidthStr::width(word);
        // A token wider than the whole box, or one that would push a link marker onto a row of its
        // own, is cut after `/`, `-`, `_` or `.` (the break points UAX #14 allows) instead of
        // inside a word. Only its first piece may be preceded by a space.
        let right = self.line_right();
        let room = right.saturating_sub(self.line_left());
        let overflows = self.cells + usize::from(self.space) + width > right;
        if (width > room || overflows && self.marker_only_line()) && has_break_point(word) {
            for piece in break_pieces(word) {
                self.whole_word(piece)?;
            }
            return Ok(());
        }
        self.whole_word(word)
    }
    pub(super) fn whole_word(&mut self, word: &str) -> Result<()> {
        self.indent()?;
        let width = UnicodeWidthStr::width(word);
        if self.cells > self.line_left()
            && self.cells + usize::from(self.space) + width > self.line_right()
        {
            self.flush()?;
            self.indent()?;
        }
        if self.space && self.cells > self.line_left() {
            self.push(' ')?;
            self.cells += 1;
        }
        for grapheme in word.graphemes(true) {
            let cw = UnicodeWidthStr::width(grapheme);
            if self.cells > self.line_left() && self.cells + cw > self.line_right() {
                self.flush()?;
                self.indent()?;
            }
            self.paint_grapheme(grapheme)?;
            self.cells += cw;
        }
        self.space = false;
        Ok(())
    }
    /// Keeps spaces and line breaks, and moves a word that does not fit to the next row. Spaces at
    /// the end of a full row hang there instead of starting the next one.
    pub(super) fn pre_wrap(&mut self, text: &str) -> Result<()> {
        let mut word = String::new();
        for grapheme in text.graphemes(true) {
            let space = matches!(grapheme, " " | "\t");
            if !space && !matches!(grapheme, "\n" | "\r\n") {
                word.push_str(grapheme);
                continue;
            }
            self.kept_word(&mut word)?;
            if !space || self.cells < self.line_right() {
                self.pre(grapheme)?;
            }
        }
        self.kept_word(&mut word)
    }
    /// Ends a row of text whose line breaks count, an empty one included.
    fn kept_row(&mut self) -> Result<()> {
        if self.line.trim().is_empty() {
            self.indent()?;
            self.line.push(postprocess::KEPT_ROW);
        }
        self.flush()
    }
    pub(super) fn kept_word(&mut self, word: &mut String) -> Result<()> {
        word.retain(|c| !c.is_control());
        if !word.is_empty() {
            self.word(word)?;
            word.clear();
        }
        Ok(())
    }
    pub(super) fn pre(&mut self, text: &str) -> Result<()> {
        for grapheme in text.graphemes(true) {
            match grapheme {
                "\n" | "\r\n" => self.kept_row()?,
                "\t" => {
                    self.indent()?;
                    let n = 4 - self.cells.saturating_sub(self.left) % 4;
                    for _ in 0..n {
                        self.push(' ')?;
                    }
                    self.cells += n;
                }
                g if !g.chars().any(char::is_control) => {
                    self.indent()?;
                    self.paint_grapheme(g)?;
                    self.cells += UnicodeWidthStr::width(g);
                }
                _ => {}
            }
        }
        Ok(())
    }
}
