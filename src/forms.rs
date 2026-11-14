use crossterm::event::{KeyCode, KeyEvent};
use metis_engine::forms::Form;
use ratatui::{
    layout::Rect,
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};
#[derive(Default)]
pub struct Editor {
    pub form: usize,
    selected: usize,
    editing: bool,
    value: String,
    pub message: String,
}
pub enum Outcome {
    Continue,
    Cancel,
    Submit,
}
impl Editor {
    pub fn new(form: usize) -> Self {
        Self {
            form,
            ..Self::default()
        }
    }
    pub fn draw(&self, f: &mut Frame<'_>, area: Rect, forms: &[Form]) {
        let Some(form) = forms.get(self.form) else {
            return;
        };
        let visible = form.visible();
        let mut lines = vec![
            format!(
                "Form {}/{} — {} {}",
                self.form + 1,
                forms.len(),
                form.method,
                form.action
            ),
            String::new(),
        ];
        for (row, &index) in visible.iter().enumerate() {
            let field = &form.fields[index];
            let value = if self.editing && row == self.selected {
                &self.value
            } else {
                &field.value
            };
            let text = if field.kind == "password" {
                "*".repeat(value.chars().count())
            } else if matches!(field.kind.as_str(), "checkbox" | "radio") {
                if field.checked {
                    "[x]".into()
                } else {
                    "[ ]".into()
                }
            } else {
                value.clone()
            };
            lines.push(format!(
                "{} {}{}: {}",
                if row == self.selected { ">" } else { " " },
                field.label,
                if field.required { " *" } else { "" },
                text
            ));
        }
        lines.push(format!(
            "{} Submit",
            if self.selected == visible.len() {
                ">"
            } else {
                " "
            }
        ));
        lines.push(String::new());
        lines.push(
            if self.editing {
                "Type value | Enter saves | Esc cancels edit"
            } else {
                "Up/Down selects | Enter edits/submits | Left/Right changes form | Esc returns"
            }
            .into(),
        );
        lines.push(self.message.clone());
        f.render_widget(Clear, area);
        let offset = self
            .selected
            .saturating_sub(area.height.saturating_sub(7) as usize);
        f.render_widget(
            Paragraph::new(lines.join("\n"))
                .scroll((offset as u16, 0))
                .block(Block::default().borders(Borders::ALL).title("Form")),
            area,
        );
    }
    pub fn paste(&mut self, text: &str) {
        if self.editing {
            crate::input::append(&mut self.value, text, 8192);
        }
    }
    pub fn key(&mut self, key: KeyEvent, forms: &mut [Form]) -> Outcome {
        let forms_count = forms.len();
        let Some(form) = forms.get_mut(self.form) else {
            return Outcome::Cancel;
        };
        let visible = form.visible();
        if self.editing {
            match key.code {
                KeyCode::Esc => self.editing = false,
                KeyCode::Backspace => {
                    crate::input::backspace(&mut self.value);
                }
                KeyCode::Char(c) => {
                    crate::input::append(&mut self.value, c.encode_utf8(&mut [0; 4]), 8192);
                }
                KeyCode::Enter => {
                    if let Some(&index) = visible.get(self.selected) {
                        form.fields[index].value = std::mem::take(&mut self.value);
                    }
                    self.editing = false;
                }
                _ => {}
            }
        } else {
            match key.code {
                KeyCode::Esc => return Outcome::Cancel,
                KeyCode::Up => self.selected = self.selected.saturating_sub(1),
                KeyCode::Down => self.selected = (self.selected + 1).min(visible.len()),
                KeyCode::Left if self.form > 0 => {
                    self.form -= 1;
                    self.selected = 0;
                    self.message.clear();
                }
                KeyCode::Right if self.form + 1 < forms_count => {
                    self.form += 1;
                    self.selected = 0;
                    self.message.clear();
                }
                KeyCode::Enter if self.selected == visible.len() => {
                    if !form.supported {
                        self.message =
                            "This form is blocked or uses an unsupported method/encoding".into();
                    } else if form.missing_required() {
                        self.message = "Fill the required fields before submitting".into();
                    } else {
                        return Outcome::Submit;
                    }
                }
                KeyCode::Enter => {
                    let index = visible[self.selected];
                    let field = &mut form.fields[index];
                    if field.readonly {
                        self.message = "Field is read-only".into();
                        return Outcome::Continue;
                    }
                    if field.kind == "checkbox" {
                        field.checked = !field.checked;
                    } else if field.kind == "radio" {
                        let name = field.name.clone();
                        for f in &mut form.fields {
                            if !name.is_empty() && f.kind == "radio" && f.name == name {
                                f.checked = false;
                            }
                        }
                        form.fields[index].checked = true;
                    } else if field.kind == "select" {
                        if !field.options.is_empty() {
                            let i = field
                                .options
                                .iter()
                                .position(|(v, _)| v == &field.value)
                                .unwrap_or(0);
                            field.value = field.options[(i + 1) % field.options.len()].0.clone();
                        }
                    } else {
                        self.value = field.value.clone();
                        self.editing = true;
                    }
                }
                _ => {}
            }
        }
        Outcome::Continue
    }
}
