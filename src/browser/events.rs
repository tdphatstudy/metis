use super::*;

impl<'a> App<'a> {
    pub(super) fn on_resize(&mut self, width: u16, height: u16) -> Result<Flow> {
        self.last_size = Some((width, height));
        if !self.tabs[self.active].page.url.is_empty() {
            self.tabs[self.active].reflow = Some(width as usize);
        } else if self.tabs[self.active].url.is_empty()
            && self.tabs[self.active].page.title == "Metis home"
        {
            self.tabs[self.active].set_page(crate::chrome::home(self.profile));
            self.tabs[self.active].scroll = 0;
            self.tabs[self.active].horizontal = 0;
        }
        Ok(Flow::Next)
    }

    pub(super) fn on_paste(&mut self, text: &str) -> Result<Flow> {
        if matches!(
            self.mode,
            Mode::Address | Mode::Find | Mode::SettingValue | Mode::Hints
        ) {
            if self.mode == Mode::Address {
                if std::mem::take(&mut self.address_selected) {
                    self.input.clear();
                    self.caret = 0;
                }
                self.caret = crate::input::insert(&mut self.input, self.caret, text);
            } else {
                crate::input::append(&mut self.input, text, 8192);
            }
        } else if self.mode == Mode::Control {
            if let Some(control) = &mut self.control {
                control.paste(text);
            }
        } else if self.mode == Mode::Form {
            self.editor.paste(text);
        } else if self.mode == Mode::History {
            crate::input::append(&mut self.history.filter, text, 512);
            self.history.refilter(self.db)?;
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
        // Like F6, a tab click works from every mode and ends whatever was being edited.
        if pointer.kind == MouseEventKind::Down(MouseButton::Left) && pointer.row == 0 {
            let width = terminal.size()?.width as usize;
            let strip = view::tab_strip(
                &tab_labels(&self.tabs, self.active, "*"),
                self.active,
                width,
            );
            if let Some(next) = view::tab_at(&strip, usize::from(pointer.column)) {
                if switch_tab(
                    &self.tx,
                    &mut self.tabs,
                    &mut self.active,
                    next,
                    terminal.size()?,
                    &mut self.status,
                ) {
                    self.mode = Mode::Browse;
                }
            }
            return Ok(Flow::Next);
        }
        let t = &mut self.tabs[self.active];
        match self.mode {
            Mode::Help => self.help_scroll = view::scrolled(self.help_scroll, wheel, usize::MAX),
            Mode::Diagnostics => {
                self.diagnostic_scroll = view::scrolled(self.diagnostic_scroll, wheel, usize::MAX)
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
                        let Some(line) = viewport.line_at(pointer.row - page_area.y) else {
                            return Ok(Flow::Next);
                        };
                        let column = usize::from(pointer.column) + usize::from(t.horizontal);
                        if let Some(index) = view::link_at(&t.page, line, column) {
                            t.link = index;
                            self.activation = Some(index);
                        }
                    }
                    MouseEventKind::Down(MouseButton::Left)
                        if (1..page_area.y).contains(&pointer.row) =>
                    {
                        self.mode = Mode::Address;
                        open_address(
                            &mut self.input,
                            &mut self.address_selected,
                            &mut self.caret,
                            &self.tabs[self.active],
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
                self.mode = self.downloads_return;
            } else {
                self.downloads_return = self.mode;
                self.mode = Mode::Downloads;
                self.download_selected = 0;
            }
            return Ok(Flow::Next);
        }
        if k.key.code == KeyCode::F(8) {
            self.mode = if self.mode == Mode::Diagnostics {
                Mode::Browse
            } else {
                Mode::Diagnostics
            };
            self.diagnostic_scroll = 0;
            return Ok(Flow::Next);
        }
        if k.key.code == KeyCode::F(1) && matches!(self.mode, Mode::Browse | Mode::Help) {
            self.mode = if self.mode == Mode::Help {
                Mode::Browse
            } else {
                Mode::Help
            };
            self.help_scroll = 0;
            return Ok(Flow::Next);
        }
        if self.mode == Mode::Help {
            match k.key.code {
                KeyCode::Esc | KeyCode::Char('q' | '?') => self.mode = Mode::Browse,
                KeyCode::Down | KeyCode::Char('j') => {
                    self.help_scroll = self.help_scroll.saturating_add(1)
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.help_scroll = self.help_scroll.saturating_sub(1)
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        if self.mode == Mode::Diagnostics {
            match k.key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Browse,
                KeyCode::Down | KeyCode::Char('j') => {
                    self.diagnostic_scroll = self.diagnostic_scroll.saturating_add(1)
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.diagnostic_scroll = self.diagnostic_scroll.saturating_sub(1)
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        if k.key.code == KeyCode::F(4) || k.ctrl && k.key.code == KeyCode::Char('h') {
            if self.mode == Mode::History {
                self.mode = self.history_return;
            } else {
                self.history_return = if matches!(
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
                self.history = HistoryView::default();
                self.history.refresh(self.db)?;
                self.mode = Mode::History;
            }
            return Ok(Flow::Next);
        }
        if k.key.code == KeyCode::F(2) {
            self.mode = Mode::Settings;
            self.setting_index = 0;
            return Ok(Flow::Next);
        }
        if k.ctrl && k.key.code == KeyCode::Char('l') {
            self.mode = Mode::Address;
            open_address(
                &mut self.input,
                &mut self.address_selected,
                &mut self.caret,
                &self.tabs[self.active],
            );
            return Ok(Flow::Next);
        }
        if k.ctrl && k.key.code == KeyCode::Char('t') {
            if self.tabs.len() == self.effective_limits.max_tabs {
                self.status = format!(
                    "Maximum {} tabs for this profile.",
                    self.effective_limits.max_tabs
                );
                return Ok(Flow::Next);
            }
            let new_tab = Tab::home(self.next_id, self.profile);
            if !activate_tab(&self.tx, &new_tab, None, &mut self.status) {
                return Ok(Flow::Next);
            }
            self.tabs.push(new_tab);
            self.next_id += 1;
            self.active = self.tabs.len() - 1;
            self.mode = Mode::Address;
            self.input.clear();
            self.address_selected = false;
            self.caret = 0;
            return Ok(Flow::Next);
        }
        if k.ctrl && k.key.code == KeyCode::Char('w') {
            let closed = Some(self.tabs[self.active].id);
            if self.tabs.len() == 1 {
                let new_tab = Tab::home(self.next_id, self.profile);
                if !activate_tab(&self.tx, &new_tab, closed, &mut self.status) {
                    return Ok(Flow::Next);
                }
                self.tabs[0] = new_tab;
                self.next_id += 1;
                self.mode = Mode::Address;
                self.input.clear();
                self.address_selected = false;
                self.caret = 0;
            } else {
                let next = if self.active + 1 < self.tabs.len() {
                    self.active + 1
                } else {
                    self.active - 1
                };
                if !activate_tab(&self.tx, &self.tabs[next], closed, &mut self.status) {
                    return Ok(Flow::Next);
                }
                self.tabs.remove(self.active);
                self.active = self.active.min(self.tabs.len() - 1);
                self.mode = Mode::Browse;
            }
            return Ok(Flow::Next);
        }
        if k.key.code == KeyCode::F(6) || (k.ctrl && k.key.code == KeyCode::Tab) {
            let next = if k.key.modifiers.contains(KeyModifiers::SHIFT) {
                (self.active + self.tabs.len() - 1) % self.tabs.len()
            } else {
                (self.active + 1) % self.tabs.len()
            };
            if switch_tab(
                &self.tx,
                &mut self.tabs,
                &mut self.active,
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
