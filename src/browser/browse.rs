use super::*;

impl<'a> App<'a> {
    pub(super) fn browse_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        let (_, _, place) = self.video_context(k.key.code);
        let tab_count = self.tabs.len();
        let t = &mut self.tabs[self.active];
        // The address already belongs to the new navigation. Never invoke
        // actions, submit fields or resolve links from the old document under it.
        let browser_key = matches!(
            k.key.code,
            KeyCode::Char('q' | 'o' | 'r' | 'E' | 'h' | 'H' | 'B' | 's' | '?' | 'y')
        ) || (k.alt && matches!(k.key.code, KeyCode::Left | KeyCode::Right));
        if t.loading.is_some() && !browser_key {
            return Ok(Flow::Next);
        }
        if let Some(video) = t.video.as_mut().filter(|_| t.loading.is_none()) {
            match k.key.code {
                KeyCode::Char(' ') => {
                    video.toggle();
                    return Ok(Flow::Next);
                }
                KeyCode::Left => {
                    video.seek(-5.);
                    return Ok(Flow::Next);
                }
                KeyCode::Right => {
                    video.seek(5.);
                    return Ok(Flow::Next);
                }
                KeyCode::Home => {
                    video.seek(-3600.);
                    return Ok(Flow::Next);
                }
                _ => {}
            }
        }
        match k.key.code {
            KeyCode::Char('v') => {
                self.video_selected = 0;
                self.mode = Mode::Videos;
            }
            KeyCode::Char('p' | 't') if !k.ctrl => {
                self.status = play(terminal, &mut self.player, place, t, None)?
            }
            KeyCode::Char('P') if !k.ctrl => {
                let link = t
                    .page
                    .links
                    .get(t.link)
                    .filter(|link| link.form.is_none() && !link.click_only)
                    .map(|link| link.target.clone());
                self.status = match link {
                    Some(link) => play(terminal, &mut self.player, place, t, Some(&link))?,
                    None => "Select a link with Tab before playing it in mpv".into(),
                };
            }
            KeyCode::Char('i') => {
                self.image_selected = 0;
                self.mode = Mode::Images;
            }
            KeyCode::Char('d' | 'D') if !k.ctrl => {
                let selected = (k.key.code == KeyCode::Char('d'))
                    .then(|| t.page.links.get(t.link))
                    .flatten()
                    .filter(|link| link.form.is_none() && !link.click_only)
                    .and_then(|link| t.link_url(&link.target).ok())
                    .map(|url| url.to_string());
                let target = selected.as_deref().unwrap_or(&t.url);
                if target.is_empty() {
                    self.status = "Open a page first.".into();
                    return Ok(Flow::Next);
                }
                match self
                    .downloads
                    .start(target, (!t.url.is_empty()).then_some(t.url.as_str()))
                {
                    Ok(id) => {
                        self.status = format!("Download #{id} queued");
                        self.downloads_return = Mode::Browse;
                        self.mode = Mode::Downloads;
                        self.download_selected = 0;
                    }
                    Err(error) => self.status = format!("Cannot start download: {error:#}"),
                }
            }
            KeyCode::Char('f') if !t.page.forms.is_empty() => {
                if t.page.csp {
                    self.status = "Form blocked by page security policy".into();
                } else {
                    self.editor = crate::forms::Editor::new(0);
                    self.mode = Mode::Form;
                }
            }
            KeyCode::Char('s') | KeyCode::F(2) => {
                self.mode = Mode::Settings;
                self.setting_index = 0;
                self.status.clear();
            }
            KeyCode::Char('q') => return Ok(self.request_quit()),
            KeyCode::Char('E') if !k.ctrl => {
                if self.effective_limits.mode == crate::limits::ResourceMode::Expanded {
                    self.status = "Already in Expanded mode.".into();
                } else if tab_count > 1 {
                    self.status =
                        "Close the other tabs first: Expanded mode restarts Metis with this page."
                            .into();
                } else if t.url.is_empty() {
                    self.status = "Open a page first.".into();
                } else if !self.downloads.begin_restart() {
                    self.status =
                        "Finish or cancel downloads in F7 before restarting in Expanded mode."
                            .into();
                } else {
                    self.reopen = Some(t.url.clone());
                    return Ok(Flow::Quit);
                }
            }
            KeyCode::Char('o') => {
                self.mode = Mode::Address;
                open_address(
                    &mut self.input,
                    &mut self.address_selected,
                    &mut self.caret,
                    t,
                );
            }
            KeyCode::Left | KeyCode::Right if k.alt => {
                // A built-in page sits above the last visited entry.
                let next = if k.key.code == KeyCode::Right {
                    Some(t.position + 1)
                } else if t.url.is_empty() {
                    Some(t.position)
                } else {
                    t.position.checked_sub(1)
                };
                if let Some(index) = next.filter(|&i| i < t.history.len()) {
                    self.pending =
                        Some(PendingNavigation::history(t.history[index].clone(), index));
                }
            }
            KeyCode::Char('R')
                if !k.ctrl && !t.page.url.is_empty() && t.image.is_none() && t.video.is_none() =>
            {
                let enabled = !t.page.reader;
                let command = crate::protocol::Command::Reader {
                    width: terminal.size()?.width as usize,
                    enabled,
                };
                self.status = if send_command(&self.tx, t, command, Some(After::Reader(enabled))) {
                    "Changing reading view…"
                } else {
                    "Page busy. Try reader mode again after loading."
                }
                .into();
            }
            KeyCode::Char('r') if !t.url.is_empty() => {
                self.pending = Some(PendingNavigation::history(t.url.clone(), t.position));
            }
            KeyCode::Down | KeyCode::Char('j') => t.scroll = t.scroll.saturating_add(1),
            KeyCode::Up | KeyCode::Char('k') => t.scroll = t.scroll.saturating_sub(1),
            KeyCode::Right => t.horizontal = t.horizontal.saturating_add(4),
            KeyCode::Left => t.horizontal = t.horizontal.saturating_sub(4),
            KeyCode::PageDown | KeyCode::Char(' ') => {
                let rows = k.viewport.page_rows(false);
                t.scroll = view::scrolled(t.scroll, rows, t.page.lines.len());
            }
            KeyCode::PageUp => {
                let rows = k.viewport.page_rows(false);
                t.scroll = view::scrolled(t.scroll, -rows, t.page.lines.len());
            }
            KeyCode::Char('d') if k.ctrl => {
                let rows = k.viewport.page_rows(true);
                t.scroll = view::scrolled(t.scroll, rows, t.page.lines.len());
            }
            KeyCode::Char('u') if k.ctrl => {
                let rows = k.viewport.page_rows(true);
                t.scroll = view::scrolled(t.scroll, -rows, t.page.lines.len());
            }
            KeyCode::Char('g') | KeyCode::Home => t.scroll = 0,
            KeyCode::Char('G') | KeyCode::End => {
                t.scroll = t.page.lines.len().saturating_sub(1).min(u16::MAX as usize) as u16
            }
            KeyCode::Tab | KeyCode::BackTab if !t.page.links.is_empty() => {
                t.link = if k.key.code == KeyCode::Tab {
                    (t.link + 1) % t.page.links.len()
                } else {
                    (t.link + t.page.links.len() - 1) % t.page.links.len()
                };
                t.scroll = k.viewport.focus_scroll(t.page.links[t.link].line, 0);
            }
            KeyCode::Enter if !t.page.links.is_empty() => self.activation = Some(t.link),
            KeyCode::Char('O') if !t.page.links.is_empty() => self.open_new = Some(t.link),
            KeyCode::Char(c) if c.is_ascii_digit() && c != '0' => {
                self.mode = Mode::Hints;
                self.input = c.to_string();
            }
            KeyCode::Char('l') => {
                self.mode = Mode::Hints;
                self.input.clear();
            }
            KeyCode::Char('/') => {
                self.mode = Mode::Find;
                self.input.clear();
            }
            KeyCode::Char('n') => t.find(*k.viewport, Step::Next, &mut self.status),
            KeyCode::Char('N') => t.find(*k.viewport, Step::Previous, &mut self.status),
            // Esc clears the search highlight; an ordinary Esc has nothing else to do here.
            KeyCode::Esc if !t.search.query.is_empty() => t.search = Search::default(),
            KeyCode::Char('[' | ']') if !k.ctrl => {
                self.status = t.jump_heading(*k.viewport, k.key.code == KeyCode::Char(']'));
            }
            KeyCode::Char('Y') if !k.ctrl => {
                self.status = t.copy_page().into();
            }
            KeyCode::Char('y') if !t.url.is_empty() => {
                crate::terminal::copy(&t.url);
                self.status = "Address copied to the clipboard.".into();
            }
            KeyCode::Char('b') if !t.url.is_empty() => {
                self.db
                    .execute("INSERT OR IGNORE INTO bookmarks VALUES(?1)", params![t.url])?;
                self.status = "Bookmark saved.".into();
            }
            KeyCode::Char('h') => {
                self.history_return = Mode::Browse;
                self.history = HistoryView::default();
                self.history.refresh(self.db)?;
                self.mode = Mode::History;
            }
            KeyCode::Char('?') => {
                self.mode = Mode::Help;
                self.help_scroll = 0;
            }
            KeyCode::Char('H' | 'B') => {
                let page = if k.key.code == KeyCode::Char('H') {
                    crate::chrome::home(self.profile)
                } else {
                    bookmarks(self.db)?
                };
                if activate_tab(&self.tx, t, Some(t.id), &mut self.status) {
                    t.show_builtin(page);
                    self.status.clear();
                }
            }
            _ => {}
        }
        Ok(Flow::Proceed)
    }
}
