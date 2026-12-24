use super::*;

impl<'a> App<'a> {
    pub(super) fn browse_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        let (_, _, place) = self.video_context(k.key.code);
        let tab_count = self.tabs.list.len();
        let t = &mut self.tabs.list[self.tabs.active];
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
                self.panels.video_selected = 0;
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
                self.panels.image_selected = 0;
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
                    .handle
                    .start(target, (!t.url.is_empty()).then_some(t.url.as_str()))
                {
                    Ok(id) => {
                        self.status = format!("Download #{id} queued");
                        self.downloads.back = Mode::Browse;
                        self.mode = Mode::Downloads;
                        self.downloads.selected = 0;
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
                self.config.row = 0;
                self.status.clear();
            }
            KeyCode::Char('q') => return Ok(self.request_quit()),
            KeyCode::Char('E') if !k.ctrl => {
                if self.config.limits.mode == crate::limits::ResourceMode::Expanded {
                    self.status = "Already in Expanded mode.".into();
                } else if tab_count > 1 {
                    self.status =
                        "Close the other tabs first: Expanded mode restarts Metis with this page."
                            .into();
                } else if t.url.is_empty() {
                    self.status = "Open a page first.".into();
                } else if !self.downloads.handle.begin_restart() {
                    self.status =
                        "Finish or cancel downloads in F7 before restarting in Expanded mode."
                            .into();
                } else {
                    self.intent.reopen = Some(t.url.clone());
                    return Ok(Flow::Quit);
                }
            }
            KeyCode::Char('o') => {
                self.mode = Mode::Address;
                open_address(
                    &mut self.field.text,
                    &mut self.field.selected,
                    &mut self.field.caret,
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
                    self.intent.pending =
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
                self.status =
                    if send_command(&self.net.tx, t, command, Some(After::Reader(enabled))) {
                        "Changing reading view…"
                    } else {
                        "Page busy. Try reader mode again after loading."
                    }
                    .into();
            }
            KeyCode::Char('r') if !t.url.is_empty() => {
                self.intent.pending = Some(PendingNavigation::history(t.url.clone(), t.position));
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
            KeyCode::Enter if !t.page.links.is_empty() => self.intent.activation = Some(t.link),
            KeyCode::Char('O') if !t.page.links.is_empty() => self.intent.open_new = Some(t.link),
            KeyCode::Char(c) if c.is_ascii_digit() && c != '0' => {
                self.mode = Mode::Hints;
                self.field.text = c.to_string();
            }
            KeyCode::Char('l') => {
                self.mode = Mode::Hints;
                self.field.text.clear();
            }
            KeyCode::Char('/') => {
                self.mode = Mode::Find;
                self.field.text.clear();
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
            KeyCode::Char('b') if !t.url.is_empty() && t.failed => {
                self.status = "This page did not load, so it was not bookmarked.".into();
            }
            KeyCode::Char('b') if !t.url.is_empty() => {
                self.db
                    .execute("INSERT OR IGNORE INTO bookmarks VALUES(?1)", params![t.url])?;
                self.status = "Bookmark saved.".into();
            }
            KeyCode::Char('x') | KeyCode::Delete
                if t.url.is_empty() && t.page.title == "Bookmarks" =>
            {
                if let Some(link) = t.page.links.get(t.link) {
                    let target = link.target.clone();
                    self.db
                        .execute("DELETE FROM bookmarks WHERE url=?1", params![target])?;
                    self.db
                        .execute("DELETE FROM bookmark_names WHERE url=?1", params![target])?;
                    let selected = t.link;
                    t.set_page(bookmarks(self.db)?);
                    t.link = selected.min(t.page.links.len().saturating_sub(1));
                    self.status = format!("Bookmark removed: {}", clean(&target));
                }
            }
            KeyCode::Char('e') if t.url.is_empty() && t.page.title == "Bookmarks" => {
                if t.page.links.get(t.link).is_some() {
                    self.mode = Mode::Rename;
                    self.field.text.clear();
                }
            }
            KeyCode::Char(':') => self.open_palette(),
            KeyCode::Char('m') => match t.page.main {
                Some(row) => {
                    t.scroll = row.min(u16::MAX as usize) as u16;
                    // Tab continues from the content, not from the menus above it.
                    if let Some(index) = t.page.links.iter().position(|link| link.line >= row) {
                        t.link = index;
                    }
                    self.status = "Main content".into();
                }
                None => self.status = "This page does not mark its main content.".into(),
            },
            KeyCode::Char('S') => {
                self.status = if t.url.is_empty() || t.failed || t.loading.is_some() {
                    "Open a page first.".into()
                } else {
                    match t.save_markdown(self.downloads.handle.directory()) {
                        Ok(path) => format!("Saved {}", path.display()),
                        Err(error) => format!("Page was not saved: {error:#}"),
                    }
                };
            }
            KeyCode::Char('u') if !k.ctrl => self.reopen_tab(),
            KeyCode::Char('h') => {
                self.panels.history_back = Mode::Browse;
                self.panels.history = HistoryView::default();
                self.panels.history.refresh(self.db)?;
                self.mode = Mode::History;
            }
            KeyCode::Char('?') => {
                self.mode = Mode::Help;
                self.panels.help_scroll = 0;
            }
            KeyCode::Char('H' | 'B') => {
                let page = if k.key.code == KeyCode::Char('H') {
                    crate::chrome::home(self.profile)
                } else {
                    bookmarks(self.db)?
                };
                if activate_tab(&self.net.tx, t, Some(t.id), &mut self.status) {
                    t.show_builtin(page);
                    self.status.clear();
                }
            }
            _ => {}
        }
        Ok(Flow::Proceed)
    }

    /// Open the most recently closed tab's page in a new tab.
    fn reopen_tab(&mut self) {
        if self.tabs.list.len() >= self.config.limits.max_tabs {
            self.status = format!(
                "Maximum {} tabs for this profile.",
                self.config.limits.max_tabs
            );
            return;
        }
        let Some(address) = self.tabs.closed.last().cloned() else {
            self.status = "No closed tab to reopen.".into();
            return;
        };
        let tab = Tab::home(self.tabs.next_id, self.profile);
        if !activate_tab(&self.net.tx, &tab, None, &mut self.status) {
            return;
        }
        self.tabs.closed.pop();
        self.tabs.list.push(tab);
        self.tabs.next_id += 1;
        self.tabs.active = self.tabs.list.len() - 1;
        self.intent.pending = Some(PendingNavigation::address(address));
    }
}
