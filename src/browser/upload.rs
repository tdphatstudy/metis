//! A native, one-shot prompt. The document never sees a local path.
use super::*;
use crate::i18n::tr;
use crate::network::{upload::File, Submission};
use ratatui::{layout::Rect, Frame};

pub(super) struct Prompt {
    key: (u64, u64),
    target: String,
    submission: Submission,
    path: String,
}
impl Prompt {
    pub(super) fn paste(&mut self, text: &str) {
        if self.submission.file.is_none() {
            crate::input::append(&mut self.path, text, 4096);
        }
    }
}
impl App<'_> {
    pub(super) fn start_upload(&mut self, target: String, submission: Submission) {
        let tab = &self.tabs.list[self.tabs.active];
        let allowed = url::Url::parse(&target).is_ok_and(|url| {
            crate::network::http_url(&url).is_ok()
                && url::Url::parse(&tab.url).is_ok_and(|u| u.origin() == url.origin())
                && crate::csp::Policy::new(&tab.url, &tab.page.policies).form(&url)
        });
        if !allowed
            || submission.source != tab.url
            || submission.method != "POST"
            || self.mode != Mode::Browse
        {
            self.status = "Upload blocked by form policy".into();
            return;
        }
        self.upload = Some(Prompt {
            key: (tab.id, tab.generation),
            target,
            submission,
            path: String::new(),
        });
        self.status.clear();
        self.mode = Mode::Upload;
    }
    pub(super) fn upload_keys(&mut self, k: &Ctx) -> Result<Flow> {
        if self.mode != Mode::Upload {
            return Ok(Flow::Proceed);
        }
        let Some(p) = self.upload.as_mut() else {
            self.mode = Mode::Browse;
            return Ok(Flow::Next);
        };
        let tab = &self.tabs.list[self.tabs.active];
        if p.key != (tab.id, tab.generation)
            || p.submission.source != tab.url
            || tab.loading.is_some()
            || k.key.code == KeyCode::Esc
        {
            self.upload = None;
            self.mode = Mode::Browse;
            self.status = "Upload cancelled".into();
            return Ok(Flow::Next);
        }
        match k.key.code {
            KeyCode::Char('y') if p.submission.file.is_some() && !k.ctrl && !k.alt => {
                if let Some(p) = self.upload.take() {
                    self.intent.pending = Some(PendingNavigation::submit(p.target, p.submission));
                }
                self.mode = Mode::Browse;
            }
            _ if p.submission.file.is_some() => {}
            KeyCode::Char('u') if k.ctrl => p.path.clear(),
            KeyCode::Backspace => {
                crate::input::backspace(&mut p.path);
            }
            KeyCode::Char(c) if !k.ctrl && !k.alt => p.paste(c.encode_utf8(&mut [0; 4])),
            KeyCode::Enter => match File::read(&p.path, &p.target) {
                Ok(file) => {
                    p.submission.file = Some(file);
                    self.status.clear();
                }
                Err(e) => self.status = clean(&e.to_string()),
            },
            _ => {}
        }
        Ok(Flow::Next)
    }
    pub(super) fn draw_upload(&self, f: &mut Frame, area: Rect) {
        let Some(p) = &self.upload else { return };
        f.render_widget(Clear, area);
        let title = if let Some(file) = &p.submission.file {
            format!(
                "{}  {} bytes · {}",
                tr("Send file?"),
                file.data.len(),
                tr("y sends · Esc cancels")
            )
        } else {
            tr("Upload file · absolute path · 4 MiB maximum").to_string()
        };
        let mut lines = vec![
            Line::styled(title, theme::strong()),
            Line::raw(clean(&p.target)),
            Line::raw(clean(&p.path)),
        ];
        if view::insecure(&p.target) {
            lines.push(Line::raw(tr("Warning: unencrypted HTTP")));
        }
        f.render_widget(
            Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }),
            area,
        );
    }
}
