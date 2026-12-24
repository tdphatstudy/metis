//! An input can be a complete application entry point with no enclosing form.
//! Keep the edit local until Enter, then let the page's event listeners handle it.
use super::*;
use crate::input;
use metis_engine::forms::Field;
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Control {
    target: usize,
    kind: String,
    name: String,
    value: String,
    caret: usize,
}
impl Control {
    pub(super) fn new(target: usize, field: &Field) -> Self {
        Self {
            target,
            name: field.name.clone(),
            kind: field.kind.clone(),
            value: field.value.clone(),
            caret: 0,
        }
    }

    pub(super) fn matches(&self, field: &Field) -> bool {
        field.node_id == Some(self.target)
            && field.kind == self.kind
            && field.name == self.name
            && field.standalone()
    }

    pub(super) fn command(&self, width: usize) -> crate::protocol::Command {
        crate::protocol::Command::Edit {
            target: self.target,
            kind: self.kind.clone(),
            value: self.value.clone(),
            width,
        }
    }

    pub(super) fn paste(&mut self, text: &str) {
        if self.kind != "select" {
            self.caret = input::insert(&mut self.value, self.caret, text);
        }
    }

    fn choice(&self, field: &Field) -> usize {
        field
            .options
            .iter()
            .position(|(value, _)| *value == self.value)
            .unwrap_or(0)
    }

    fn key(&mut self, k: &Ctx, field: &Field) {
        if self.kind == "select" {
            let n = field.options.len();
            if n == 0 {
                return;
            }
            let pos = self.choice(field);
            let index = match k.key.code {
                KeyCode::Home => 0,
                KeyCode::End => n - 1,
                KeyCode::Up | KeyCode::Left => (pos + n - 1) % n,
                KeyCode::Down | KeyCode::Right => (pos + 1) % n,
                _ => return,
            };
            self.value.clone_from(&field.options[index].0);
            return;
        }
        match k.key.code {
            KeyCode::Home => self.caret = self.value.len(),
            KeyCode::End => self.caret = 0,
            KeyCode::Left => self.caret = input::left(&self.value, self.caret),
            KeyCode::Right => self.caret = input::right(&self.value, self.caret),
            KeyCode::Delete => self.caret = input::delete_at(&mut self.value, self.caret),
            KeyCode::Backspace => self.caret = input::backspace_at(&mut self.value, self.caret),
            KeyCode::Char('u') if k.ctrl => {
                self.value.clear();
                self.caret = 0;
            }
            KeyCode::Char(c) if !k.ctrl && !k.alt => self.paste(c.encode_utf8(&mut [0; 4])),
            _ => {}
        }
    }

    pub(super) fn draw(
        control: Option<&Self>,
        page: &Page,
        frame: &mut ratatui::Frame<'_>,
        area: ratatui::layout::Rect,
    ) {
        frame.render_widget(Clear, area);
        let current = control.and_then(|edit| {
            page.controls
                .iter()
                .find(|f| edit.matches(f))
                .map(|field| (edit, field))
        });
        let Some((edit, field)) = current else {
            frame.render_widget(
                Paragraph::new("Control changed. Esc returns to the page."),
                area,
            );
            return;
        };
        let label = field.label.replace(['\n', '\t'], " ");
        if edit.kind == "select" {
            let index = edit.choice(field);
            let text = format!(
                "Choose · ↑/↓ changes · Enter applies · Esc cancels · {label}\n{}/{}  {}",
                index + 1,
                field.options.len(),
                field.options[index].1
            );
            frame.render_widget(Paragraph::new(text), area);
        } else {
            let (value, caret) = if edit.kind == "password" {
                let count = edit.value.graphemes(true).count();
                let after = edit.value[edit.value.len() - edit.caret..]
                    .graphemes(true)
                    .count();
                ("*".repeat(count), after)
            } else {
                (edit.value.replace(['\n', '\t'], " "), edit.caret)
            };
            let (tail, pos) = input::window(&value, caret, area.width as usize);
            frame.render_widget(
                Paragraph::new(format!(
                    "Edit · Enter applies · Esc cancels · Ctrl+U clears · {label}\n{tail}"
                )),
                area,
            );
            if area.height > 1 && area.width > 0 {
                frame.set_cursor_position((area.x + (pos as u16).min(area.width - 1), area.y + 1));
            }
        }
    }
}

impl App<'_> {
    pub(super) fn control_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        if self.mode != Mode::Control {
            return Ok(Flow::Proceed);
        }
        if k.key.code == KeyCode::Esc {
            self.control = None;
            self.mode = Mode::Browse;
            return Ok(Flow::Next);
        }
        let tab = &mut self.tabs.list[self.tabs.active];
        if let Some(edit) = self.control.as_mut() {
            if let Some(field) = tab.page.controls.iter().find(|field| edit.matches(field)) {
                if k.key.code == KeyCode::Enter {
                    if send_command(
                        &self.net.tx,
                        tab,
                        edit.command(terminal.size()?.width as usize),
                        None,
                    ) {
                        self.mode = Mode::Browse;
                        self.control = None;
                    } else {
                        self.status = "Request queue full; try again".into();
                    }
                } else {
                    edit.key(k, field);
                }
            }
        }
        Ok(Flow::Next)
    }
}
