//! A filterable list of commands, so that no key has to be remembered. Running an entry is
//! the same as pressing its key.
use super::*;
use crossterm::event::KeyEvent;

/// Label, key code and modifiers.
type Command = (&'static str, KeyCode, KeyModifiers);
const NONE: KeyModifiers = KeyModifiers::NONE;
const CTRL: KeyModifiers = KeyModifiers::CONTROL;
const ALT: KeyModifiers = KeyModifiers::ALT;
const COMMANDS: &[Command] = &[
    ("Open address or search  (Ctrl+L)", KeyCode::Char('l'), CTRL),
    ("New tab  (Ctrl+T)", KeyCode::Char('t'), CTRL),
    ("Close tab  (Ctrl+W)", KeyCode::Char('w'), CTRL),
    ("Reopen closed tab  (u)", KeyCode::Char('u'), NONE),
    ("Restore last session  (F9)", KeyCode::F(9), NONE),
    ("Back  (Alt+Left)", KeyCode::Left, ALT),
    ("Forward  (Alt+Right)", KeyCode::Right, ALT),
    ("Reload  (r)", KeyCode::Char('r'), NONE),
    ("Home  (H)", KeyCode::Char('H'), NONE),
    ("Find in page  (/)", KeyCode::Char('/'), NONE),
    ("Jump to main content  (m)", KeyCode::Char('m'), NONE),
    ("Reader view  (R)", KeyCode::Char('R'), NONE),
    ("Add bookmark  (b)", KeyCode::Char('b'), NONE),
    ("Bookmarks  (B)", KeyCode::Char('B'), NONE),
    ("History  (h)", KeyCode::Char('h'), NONE),
    ("Downloads  (F7)", KeyCode::F(7), NONE),
    ("Save page as Markdown  (S)", KeyCode::Char('S'), NONE),
    ("Save page file  (D)", KeyCode::Char('D'), NONE),
    ("Copy address  (y)", KeyCode::Char('y'), NONE),
    ("Copy page text  (Y)", KeyCode::Char('Y'), NONE),
    ("Images in page  (i)", KeyCode::Char('i'), NONE),
    ("Videos in page  (v)", KeyCode::Char('v'), NONE),
    ("Page diagnostics  (F8)", KeyCode::F(8), NONE),
    ("Settings  (s)", KeyCode::Char('s'), NONE),
    ("Keyboard help  (?)", KeyCode::Char('?'), NONE),
    ("Quit  (q)", KeyCode::Char('q'), NONE),
];

fn matching(filter: &str) -> Vec<&'static Command> {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    COMMANDS
        .iter()
        .filter(|(label, ..)| {
            let label = label.to_lowercase();
            words.iter().all(|word| label.contains(word))
        })
        .collect()
}

impl<'a> App<'a> {
    pub(super) fn open_palette(&mut self) {
        self.mode = Mode::Palette;
        self.field.text.clear();
        self.panels.palette_selected = 0;
    }

    pub(super) fn palette_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        if self.mode != Mode::Palette {
            return Ok(Flow::Proceed);
        }
        let found = matching(&self.field.text);
        match k.key.code {
            KeyCode::Esc => self.mode = Mode::Browse,
            KeyCode::Up => {
                self.panels.palette_selected = self.panels.palette_selected.saturating_sub(1)
            }
            KeyCode::Down | KeyCode::Tab => {
                self.panels.palette_selected =
                    (self.panels.palette_selected + 1).min(found.len().saturating_sub(1))
            }
            KeyCode::Backspace => {
                crate::input::backspace(&mut self.field.text);
                self.panels.palette_selected = 0;
            }
            KeyCode::Char('u') if k.ctrl => {
                self.field.text.clear();
                self.panels.palette_selected = 0;
            }
            KeyCode::Char(c) if !k.ctrl && !k.alt => {
                crate::input::append(&mut self.field.text, c.encode_utf8(&mut [0; 4]), 64);
                self.panels.palette_selected = 0;
            }
            KeyCode::Enter => {
                if let Some(&&(_, code, modifiers)) = found.get(self.panels.palette_selected) {
                    self.mode = Mode::Browse;
                    // Not remapped: the list names what each command does.
                    let flow =
                        self.dispatch_key(terminal, KeyEvent::new(code, modifiers), k.viewport)?;
                    return Ok(if flow == Flow::Quit {
                        Flow::Quit
                    } else {
                        Flow::Next
                    });
                }
            }
            _ => {}
        }
        Ok(Flow::Next)
    }

    pub(super) fn draw_palette(&self, f: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        f.render_widget(Clear, area);
        let found = matching(&self.field.text);
        let mut lines = vec![
            Line::raw(format!("Command: {}", self.field.text)),
            Line::raw(""),
        ];
        let visible = (area.height.saturating_sub(2) as usize).max(1);
        let first = self.panels.palette_selected.saturating_sub(visible - 1);
        for (index, (label, ..)) in found.iter().enumerate().skip(first).take(visible) {
            let active = index == self.panels.palette_selected;
            let mark = if active { ">" } else { " " };
            lines.push(Line::styled(format!("{mark} {label}"), theme::row(active)));
        }
        if found.is_empty() {
            lines.push(Line::raw("No matching command"));
        }
        f.render_widget(Paragraph::new(lines), area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_of_the_filter_must_match() {
        assert_eq!(matching("").len(), COMMANDS.len());
        assert_eq!(matching("tab NEW").len(), 1);
        assert!(matching("no such command").is_empty());
    }
}
