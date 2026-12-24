//! The question for a name and password when a server answers 401 with a Basic challenge.
use super::draw::Paint;
use super::*;
use crate::{
    i18n::tr,
    network::auth::{Challenge, Login},
};
use ratatui::{layout::Rect, Frame};
use unicode_width::UnicodeWidthStr;

const FIELD_BYTES: usize = 1024;

pub(super) struct SignIn {
    tab: u64,
    challenge: Challenge,
    login: Login,
    on_password: bool,
}

impl SignIn {
    pub(super) fn new(tab: u64, challenge: Challenge) -> Self {
        Self {
            tab,
            challenge,
            login: Login {
                user: String::new(),
                password: String::new(),
            },
            on_password: false,
        }
    }
    fn field(&mut self) -> &mut String {
        if self.on_password {
            &mut self.login.password
        } else {
            &mut self.login.user
        }
    }
    pub(super) fn paste(&mut self, text: &str) {
        crate::input::append(self.field(), text, FIELD_BYTES);
    }
    /// A login over plain HTTP can be read on the way, except on this machine.
    fn exposed(&self) -> bool {
        view::insecure(&self.challenge.origin)
    }
}

impl App<'_> {
    pub(super) fn sign_in_keys(&mut self, k: &Ctx) -> Result<Flow> {
        if self.mode != Mode::SignIn {
            return Ok(Flow::Proceed);
        }
        let Some(form) = self.sign_in.as_mut() else {
            self.mode = Mode::Browse;
            return Ok(Flow::Next);
        };
        match k.key.code {
            KeyCode::Esc => {
                self.sign_in = None;
                self.mode = Mode::Browse;
                self.status = "Not signed in · r asks again".into();
            }
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Up | KeyCode::Down => {
                form.on_password = !form.on_password
            }
            KeyCode::Backspace => {
                crate::input::backspace(form.field());
            }
            KeyCode::Char('u') if k.ctrl => form.field().clear(),
            KeyCode::Char(c) if !k.ctrl && !k.alt => form.paste(c.encode_utf8(&mut [0; 4])),
            KeyCode::Enter if !form.on_password => form.on_password = true,
            KeyCode::Enter => {
                // The colon separates name and password on the wire.
                if form.login.user.contains(':') {
                    self.status = "A user name cannot contain a colon".into();
                    return Ok(Flow::Next);
                }
                let tab = &self.tabs.list[self.tabs.active];
                if tab.id == form.tab {
                    self.net
                        .logins
                        .set(&form.challenge.origin, form.login.clone());
                    self.intent.pending =
                        Some(PendingNavigation::history(tab.url.clone(), tab.position));
                }
                self.sign_in = None;
                self.mode = Mode::Browse;
            }
            _ => {}
        }
        Ok(Flow::Next)
    }

    pub(super) fn draw_sign_in(&self, f: &mut Frame, area: Rect, paint: &Paint) {
        let Some(form) = &self.sign_in else {
            return;
        };
        f.render_widget(Clear, area);
        let warning = theme::tone(paint.depth, theme::Tone::Warning);
        let mut lines = vec![
            Line::styled(
                format!("{} {}", tr("Sign in to"), clean(&form.challenge.origin)),
                theme::strong(),
            ),
            // The server's words: quoted, so they do not pass for Metis's own.
            Line::styled(
                format!(
                    "{}: \"{}\"",
                    tr("The site says"),
                    clean(&form.challenge.realm)
                ),
                theme::dim(),
            ),
            Line::raw(""),
        ];
        if form.challenge.refused {
            lines.push(Line::styled(
                tr("The server did not accept that name or password."),
                warning,
            ));
        }
        if form.exposed() {
            lines.push(Line::styled(
                tr("This connection is not encrypted: others can read the password."),
                warning,
            ));
        }
        let hidden = "*".repeat(form.login.password.chars().count());
        for (name, value, active) in [
            ("User name", form.login.user.as_str(), !form.on_password),
            ("Password", hidden.as_str(), form.on_password),
        ] {
            let label = format!("{} {}: ", if active { ">" } else { " " }, tr(name));
            let room = (area.width as usize).saturating_sub(label.width() + 1);
            let shown = crate::input::tail(value, room);
            if active && (lines.len() as u16) < area.height {
                let column = (label.width() + shown.width()) as u16;
                f.set_cursor_position((
                    area.x + column.min(area.width.saturating_sub(1)),
                    area.y + lines.len() as u16,
                ));
            }
            lines.push(Line::styled(format!("{label}{shown}"), theme::row(active)));
        }
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            tr("Kept in memory until Metis ends, for this site only."),
            theme::dim(),
        ));
        f.render_widget(Paragraph::new(lines), area);
    }
}
