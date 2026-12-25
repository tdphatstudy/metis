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
    invalidated: bool,
    value: String,
    pub message: String,
}
pub enum Outcome {
    Continue,
    Cancel,
    /// The node of the chosen button, if the form has any.
    Submit(Option<usize>),
}
/// A form without a button can still be submitted.
fn button_rows(form: &Form) -> usize {
    form.buttons().count().max(1)
}
impl Editor {
    pub fn new(form: usize) -> Self {
        Self {
            form,
            ..Self::default()
        }
    }
    /// A timer can move, remove or replace the form while the reader is
    /// typing. Never apply an edit to a different control occupying its row.
    pub fn refresh(&mut self, previous: &[Form], current: &[Form]) {
        if self.invalidated {
            return;
        }
        let Some(old) = previous.get(self.form) else {
            self.invalidate();
            return;
        };
        let index = match old.node_id {
            Some(id) => current.iter().position(|f| f.node_id == Some(id)),
            None => Some(self.form),
        };
        let Some((index, form)) = index.and_then(|i| current.get(i).map(|form| (i, form))) else {
            self.invalidate();
            return;
        };
        if form.node_id != old.node_id {
            self.invalidate();
            return;
        }
        self.form = index;
        let before = old.visible();
        let after = form.visible();
        if let Some(row) = self.selected.checked_sub(before.len()) {
            // The buttons follow the visible fields. Stay on the same button, or stop.
            let node = |form: &Form, row: usize| form.buttons().nth(row).map(|b| b.node_id);
            let chosen = node(old, row);
            match (0..button_rows(form)).find(|&other| node(form, other) == chosen) {
                Some(other) => self.selected = after.len() + other,
                None => self.invalidate(),
            }
            return;
        }
        let Some(field) = before.get(self.selected).map(|&i| &old.fields[i]) else {
            self.invalidate();
            return;
        };
        let selected = after.iter().enumerate().position(|(row, &i)| {
            let other = &form.fields[i];
            field.node_id == other.node_id
                && (field.node_id.is_some() || row == self.selected)
                && field.kind == other.kind
                && field.name == other.name
                && (!self.editing || !other.readonly)
        });
        if let Some(row) = selected {
            self.selected = row;
        } else {
            self.invalidate();
        }
    }

    pub fn invalidate(&mut self) {
        self.editing = false;
        self.value.clear();
        self.invalidated = true;
    }

    pub fn draw(&self, f: &mut Frame<'_>, area: Rect, forms: &[Form]) {
        if self.invalidated {
            f.render_widget(Clear, area);
            f.render_widget(
                Paragraph::new("Form changed. Press Esc to return to the page.")
                    .block(Block::default().borders(Borders::ALL).title("Form")),
                area,
            );
            return;
        }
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
        for row in 0..button_rows(form) {
            let active = self.selected == visible.len() + row;
            let label = form.buttons().nth(row).map_or("Submit", |b| &b.label);
            lines.push(format!("{} [ {label} ]", if active { ">" } else { " " }));
        }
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
        if self.invalidated {
            return if key.code == KeyCode::Esc {
                Outcome::Cancel
            } else {
                Outcome::Continue
            };
        }
        let forms_count = forms.len();
        let Some(form) = forms.get_mut(self.form) else {
            return Outcome::Cancel;
        };
        let visible = form.visible();
        if self.editing {
            match key.code {
                KeyCode::Esc => {
                    self.editing = false;
                    self.value.clear();
                }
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
                KeyCode::Down => {
                    self.selected = (self.selected + 1).min(visible.len() + button_rows(form) - 1)
                }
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
                KeyCode::Enter if self.selected >= visible.len() => {
                    if !form.supported {
                        self.message =
                            "This form is blocked or uses an unsupported method/encoding".into();
                    } else if let Some((field, reason)) = form.problem() {
                        self.message = format!("Not submitted: {} {reason}", field.label);
                    } else {
                        let button = form.buttons().nth(self.selected - visible.len());
                        return Outcome::Submit(button.and_then(|button| button.node_id));
                    }
                }
                KeyCode::Enter => {
                    let Some(&index) = visible.get(self.selected) else {
                        self.invalidate();
                        return Outcome::Continue;
                    };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;
    use metis_engine::forms::Field;

    fn form(id: usize, field_ids: &[usize]) -> Form {
        Form {
            node_id: Some(id),
            action: "/save".into(),
            method: "POST".into(),
            supported: true,
            multipart: false,
            novalidate: false,
            fields: field_ids
                .iter()
                .map(|&node| Field {
                    node_id: Some(node),
                    name: "name".into(),
                    label: "name".into(),
                    kind: "password".into(),
                    value: String::new(),
                    checked: false,
                    readonly: false,
                    required: false,
                    disabled: false,
                    options: vec![],
                    form_action: None,
                    form_method: None,
                    suggests: false,
                })
                .collect(),
        }
    }
    fn enter() -> KeyEvent {
        KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)
    }

    #[test]
    fn edit_follows_its_node_through_form_and_field_reorder() {
        let mut previous = [form(1, &[2, 3])];
        let mut editor = Editor::new(0);
        editor.key(enter(), &mut previous);
        editor.paste("draft");
        let mut current = [form(4, &[5]), form(1, &[3, 2])];
        editor.refresh(&previous, &current);
        assert_eq!(editor.form, 1);
        editor.key(enter(), &mut current);
        assert_eq!(current[1].fields[1].value, "draft");
        assert!(current[1].fields[0].value.is_empty());
        assert!(current[0].fields[0].value.is_empty());
    }

    #[test]
    fn stale_edits_do_not_move_to_replacements_or_become_visible() {
        let mut text = form(1, &[2]);
        text.fields[0].kind = "text".into();
        let mut readonly = form(1, &[2]);
        readonly.fields[0].readonly = true;
        for mut current in [
            vec![],
            vec![form(4, &[2])],
            vec![form(1, &[3])],
            vec![form(1, &[])],
            vec![text],
            vec![readonly],
        ] {
            let mut previous = [form(1, &[2])];
            let mut editor = Editor::new(0);
            editor.key(enter(), &mut previous);
            editor.paste("draft");
            editor.refresh(&previous, &current);
            assert!(editor.invalidated && editor.value.is_empty());
            assert!(matches!(
                editor.key(enter(), &mut current),
                Outcome::Continue
            ));
            assert!(current
                .iter()
                .all(|f| f.fields.iter().all(|f| f.value.is_empty())));
        }
    }
}
