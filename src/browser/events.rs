use super::*;

impl<'a> App<'a> {
    pub(super) fn on_resize(&mut self, width: u16, height: u16) -> Result<Flow> {
        self.last_size = Some((width, height));
        if !self.tabs.list[self.tabs.active].page.url.is_empty() {
            self.tabs.list[self.tabs.active].reflow = Some(width as usize);
        } else if self.tabs.list[self.tabs.active].url.is_empty()
            && self.tabs.list[self.tabs.active].page.title == "Metis home"
        {
            self.tabs.list[self.tabs.active].set_page(home_page(self.db, self.profile));
            self.tabs.list[self.tabs.active].scroll = 0;
            self.tabs.list[self.tabs.active].horizontal = 0;
        }
        Ok(Flow::Next)
    }

    pub(super) fn on_paste(&mut self, text: &str) -> Result<Flow> {
        if matches!(
            self.mode,
            Mode::Address
                | Mode::Find
                | Mode::SettingValue
                | Mode::Hints
                | Mode::Rename
                | Mode::ImportBookmarks
        ) {
            if self.mode == Mode::Address {
                if std::mem::take(&mut self.field.selected) {
                    self.field.text.clear();
                    self.field.caret = 0;
                }
                self.field.caret =
                    crate::input::insert(&mut self.field.text, self.field.caret, text);
            } else {
                crate::input::append(&mut self.field.text, text, 8192);
            }
        } else if self.mode == Mode::Control {
            if let Some(control) = &mut self.tabs.list[self.tabs.active].control {
                control.paste(text);
            }
        } else if self.mode == Mode::Upload {
            if let Some(prompt) = &mut self.upload {
                prompt.paste(text);
            }
        } else if self.mode == Mode::SignIn {
            if let Some(form) = &mut self.sign_in {
                form.paste(text);
            }
        } else if self.mode == Mode::Form {
            self.tabs.list[self.tabs.active].editor.paste(text);
        } else if self.mode == Mode::History {
            crate::input::append(&mut self.panels.history.filter, text, 512);
            self.panels.history.refilter(self.db)?;
        }
        Ok(Flow::Next)
    }

    pub(super) fn on_mouse<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        pointer: crossterm::event::MouseEvent,
        page_area: ratatui::layout::Rect,
        viewport: &Viewport,
    ) -> Result<Flow> {
        use crossterm::event::{MouseButton, MouseEventKind};
        let inside = pointer.row >= page_area.y
            && pointer.row < page_area.bottom()
            && pointer.column < page_area.right();
        let wheel: isize = match pointer.kind {
            MouseEventKind::ScrollDown => 3,
            MouseEventKind::ScrollUp => -3,
            _ => 0,
        };
        // Like F6, a tab click works from every mode.
        if pointer.kind == MouseEventKind::Down(MouseButton::Left) && pointer.row == 0 {
            let width = terminal.size()?.width as usize;
            let strip = view::tab_strip(
                &tab_labels(&self.tabs.list, self.tabs.active, "*"),
                self.tabs.active,
                width,
            );
            if let Some(next) = view::tab_at(&strip, usize::from(pointer.column)) {
                if next != self.tabs.active {
                    self.status.clear();
                }
                if switch_tab(
                    &self.net.tx,
                    &mut self.tabs.list,
                    &mut self.tabs.active,
                    next,
                    terminal.size()?,
                    &mut self.status,
                ) {
                    self.mode = Mode::Browse;
                }
            }
            return Ok(Flow::Next);
        }
        let t = &mut self.tabs.list[self.tabs.active];
        match self.mode {
            Mode::Help => {
                self.panels.help_scroll = view::scrolled(self.panels.help_scroll, wheel, usize::MAX)
            }
            Mode::Diagnostics => {
                self.panels.diagnostic_scroll =
                    view::scrolled(self.panels.diagnostic_scroll, wheel, usize::MAX)
            }
            Mode::Browse if t.loading.is_some() && inside => return Ok(Flow::Next),
            Mode::Browse if t.loading.is_some() || (t.image.is_none() && t.video.is_none()) => {
                match pointer.kind {
                    MouseEventKind::ScrollDown | MouseEventKind::ScrollUp if inside => {
                        t.scroll = view::scrolled(t.scroll, wheel, t.page.lines.len());
                    }
                    MouseEventKind::ScrollRight if inside => {
                        t.horizontal = t.horizontal.saturating_add(4)
                    }
                    MouseEventKind::ScrollLeft if inside => {
                        t.horizontal = t.horizontal.saturating_sub(4)
                    }
                    MouseEventKind::Down(MouseButton::Left) if inside => {
                        let Some((line, mut column)) =
                            viewport.hit(pointer.row - page_area.y, pointer.column)
                        else {
                            return Ok(Flow::Next);
                        };
                        if t.popup.is_none() {
                            column += usize::from(t.horizontal);
                        }
                        let video = t.page.videos.iter().position(|video| {
                            (video.line..video.line + video.height).contains(&line)
                                && (video.column..video.column + video.width).contains(&column)
                        });
                        if let Some(video) = video {
                            self.play_in_page(terminal, video)?;
                        } else if let Some(index) = pictures::image_at(&t.page, line, column) {
                            // The link it belongs to has its number right before the picture.
                            let image = &t.page.images[index];
                            let link = view::link_before(&t.page, image.line, image.column);
                            if let Some(link) = link {
                                t.link = link;
                                self.intent.activation = Some(link);
                            } else {
                                self.panels.image_selected = index;
                                self.open_image(terminal, Mode::Browse)?;
                            }
                        } else if let Some(index) = view::link_at(&t.page, line, column) {
                            t.link = index;
                            self.intent.activation = Some(index);
                        }
                    }
                    MouseEventKind::Down(MouseButton::Left)
                        if (1..page_area.y).contains(&pointer.row) =>
                    {
                        self.mode = Mode::Address;
                        open_address(
                            &mut self.field.text,
                            &mut self.field.selected,
                            &mut self.field.caret,
                            &self.tabs.list[self.tabs.active],
                        );
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(Flow::Next)
    }

    pub(super) fn global_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        if k.ctrl && k.key.code == KeyCode::Char('c') {
            return Ok(self.request_quit());
        }
        if k.key.code == KeyCode::F(9) {
            self.restore_session();
            return Ok(Flow::Next);
        }
        if k.key.code == KeyCode::F(7) {
            if self.mode == Mode::Downloads {
                self.mode = self.downloads.back;
            } else {
                self.downloads.back = self.mode;
                self.mode = Mode::Downloads;
                self.downloads.selected = 0;
            }
            return Ok(Flow::Next);
        }
        if k.key.code == KeyCode::F(8) {
            self.mode = if self.mode == Mode::Diagnostics {
                Mode::Browse
            } else {
                Mode::Diagnostics
            };
            self.panels.diagnostic_scroll = 0;
            return Ok(Flow::Next);
        }
        if k.key.code == KeyCode::F(1) && matches!(self.mode, Mode::Browse | Mode::Help) {
            self.mode = if self.mode == Mode::Help {
                Mode::Browse
            } else {
                Mode::Help
            };
            self.panels.help_scroll = 0;
            return Ok(Flow::Next);
        }
        if self.mode == Mode::Help {
            match k.key.code {
                KeyCode::Esc | KeyCode::Char('q' | '?') => self.mode = Mode::Browse,
                KeyCode::Down | KeyCode::Char('j') => {
                    self.panels.help_scroll = self.panels.help_scroll.saturating_add(1)
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.panels.help_scroll = self.panels.help_scroll.saturating_sub(1)
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        if self.mode == Mode::Diagnostics {
            match k.key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Browse,
                KeyCode::Down | KeyCode::Char('j') => {
                    self.panels.diagnostic_scroll = self.panels.diagnostic_scroll.saturating_add(1)
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.panels.diagnostic_scroll = self.panels.diagnostic_scroll.saturating_sub(1)
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        if k.key.code == KeyCode::F(4) || k.ctrl && k.key.code == KeyCode::Char('h') {
            if self.mode == Mode::History {
                self.mode = self.panels.history_back;
            } else {
                self.panels.history_back = if matches!(
                    self.mode,
                    Mode::Downloads
                        | Mode::Images
                        | Mode::ImageView
                        | Mode::Videos
                        | Mode::VideoView
                ) {
                    Mode::Browse
                } else {
                    self.mode
                };
                self.panels.history = HistoryView::default();
                self.panels.history.refresh(self.db)?;
                self.mode = Mode::History;
            }
            return Ok(Flow::Next);
        }
        if k.key.code == KeyCode::F(2) {
            self.open_settings();
            return Ok(Flow::Next);
        }
        if k.ctrl && k.key.code == KeyCode::Char('l') {
            self.mode = Mode::Address;
            open_address(
                &mut self.field.text,
                &mut self.field.selected,
                &mut self.field.caret,
                &self.tabs.list[self.tabs.active],
            );
            return Ok(Flow::Next);
        }
        if k.ctrl && k.key.code == KeyCode::Char('t') {
            if self.tabs.list.len() == self.config.limits.max_tabs {
                self.status = format!(
                    "Maximum {} tabs for this profile.",
                    self.config.limits.max_tabs
                );
                return Ok(Flow::Next);
            }
            let mut new_tab = Tab::home(self.tabs.next_id, self.profile);
            new_tab.set_page(home_page(self.db, self.profile));
            self.status.clear();
            if !activate_tab(&self.net.tx, &new_tab, None, &mut self.status) {
                return Ok(Flow::Next);
            }
            self.tabs.list.push(new_tab);
            self.tabs.next_id += 1;
            self.tabs.active = self.tabs.list.len() - 1;
            self.mode = Mode::Address;
            self.field.text.clear();
            self.field.selected = false;
            self.field.caret = 0;
            return Ok(Flow::Next);
        }
        if k.ctrl && k.key.code == KeyCode::Char('w') {
            let closed = Some(self.tabs.list[self.tabs.active].id);
            let address = {
                let tab = &self.tabs.list[self.tabs.active];
                if tab.url.is_empty() {
                    tab.history.get(tab.position).cloned()
                } else {
                    Some(tab.url.clone())
                }
            };
            self.status.clear();
            if self.tabs.list.len() == 1 {
                let mut new_tab = Tab::home(self.tabs.next_id, self.profile);
                new_tab.set_page(home_page(self.db, self.profile));
                if !activate_tab(&self.net.tx, &new_tab, closed, &mut self.status) {
                    return Ok(Flow::Next);
                }
                self.tabs.list[0] = new_tab;
                self.tabs.next_id += 1;
                self.mode = Mode::Address;
                self.field.text.clear();
                self.field.selected = false;
                self.field.caret = 0;
            } else {
                let next = if self.tabs.active + 1 < self.tabs.list.len() {
                    self.tabs.active + 1
                } else {
                    self.tabs.active - 1
                };
                if !activate_tab(
                    &self.net.tx,
                    &self.tabs.list[next],
                    closed,
                    &mut self.status,
                ) {
                    return Ok(Flow::Next);
                }
                self.tabs.list.remove(self.tabs.active);
                self.tabs.active = self.tabs.active.min(self.tabs.list.len() - 1);
                self.mode = Mode::Browse;
            }
            if let Some(address) = address {
                if self.tabs.closed.len() == 10 {
                    self.tabs.closed.remove(0);
                }
                self.tabs.closed.push(address);
            }
            return Ok(Flow::Next);
        }
        if k.ctrl && k.key.code == KeyCode::Char('p') {
            self.open_palette();
            return Ok(Flow::Next);
        }
        // Alt+9 is the last tab, however many there are.
        let numbered = match k.key.code {
            KeyCode::Char('9') if k.alt => Some(self.tabs.list.len() - 1),
            KeyCode::Char(c @ '1'..='8') if k.alt => Some(c as usize - '1' as usize),
            _ => None,
        };
        if numbered.is_some_and(|index| index >= self.tabs.list.len()) {
            self.status = "No tab with that number".into();
            return Ok(Flow::Next);
        }
        if numbered.is_some()
            || k.key.code == KeyCode::F(6)
            || (k.ctrl && k.key.code == KeyCode::Tab)
        {
            let next = if let Some(index) = numbered {
                index
            } else if k.key.modifiers.contains(KeyModifiers::SHIFT) {
                (self.tabs.active + self.tabs.list.len() - 1) % self.tabs.list.len()
            } else {
                (self.tabs.active + 1) % self.tabs.list.len()
            };
            self.status.clear();
            if switch_tab(
                &self.net.tx,
                &mut self.tabs.list,
                &mut self.tabs.active,
                next,
                terminal.size()?,
                &mut self.status,
            ) {
                self.mode = Mode::Browse;
            }
            return Ok(Flow::Next);
        }
        Ok(Flow::Proceed)
    }
}
