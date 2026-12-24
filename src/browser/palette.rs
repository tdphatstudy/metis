//! A filterable list of commands, so that no key has to be remembered. Running an entry is
//! the same as pressing its key.
use super::keymap::{self, Command};
use super::*;
use crate::i18n::tr;
use crossterm::event::KeyEvent;

fn commands() -> impl Iterator<Item = &'static Command> {
    keymap::BINDINGS
        .iter()
        .filter_map(|binding| binding.command.as_ref())
}

fn matching(filter: &str) -> Vec<&'static Command> {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    commands()
        .filter(|(label, ..)| {
            // Either language finds a command.
            let label = format!("{label} {}", tr(label)).to_lowercase();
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
            Line::raw(format!("{}: {}", tr("Command"), self.field.text)),
            Line::raw(""),
        ];
        let visible = (area.height.saturating_sub(2) as usize).max(1);
        let first = self.panels.palette_selected.saturating_sub(visible - 1);
        for (index, (label, ..)) in found.iter().enumerate().skip(first).take(visible) {
            let active = index == self.panels.palette_selected;
            let mark = if active { ">" } else { " " };
            lines.push(Line::styled(
                format!("{mark} {}", tr(label)),
                theme::row(active),
            ));
        }
        if found.is_empty() {
            lines.push(Line::raw(tr("No matching command")));
        }
        f.render_widget(Paragraph::new(lines), area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_of_the_filter_must_match() {
        assert_eq!(matching("").len(), commands().count());
        assert_eq!(matching("tab NEW").len(), 1);
        assert!(matching("no such command").is_empty());
    }
}
