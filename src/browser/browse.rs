use super::*;

/// The status after characters typed during a load were thrown away.
pub(super) const DROPPED_TYPING: &str = "Page is still loading; keys were ignored";
/// A silence this long ends a run of typing.
const TYPING_PAUSE: std::time::Duration = std::time::Duration::from_millis(700);

/// Characters thrown away because the page was loading.
#[derive(Clone, Copy)]
pub(super) struct Dropped {
    at: std::time::Instant,
    character: char,
    /// How often `character` came in a row. No word repeats a letter three times, so more
    /// than that is a key being held down.
    run: u32,
}

impl Dropped {
    /// Whether `c`, typed now, still belongs to the words that were thrown away.
    fn continues(&self, c: char, now: std::time::Instant) -> bool {
        now.duration_since(self.at) < TYPING_PAUSE && !(self.character == c && self.run >= 2)
    }
    fn then(previous: Option<Self>, c: char, at: std::time::Instant) -> Self {
        let run = match previous {
            Some(last) if last.character == c => last.run.saturating_add(1),
            _ => 1,
        };
        Self {
            at,
            character: c,
            run,
        }
    }
}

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
        // Someone typing a word here means it for one place. Once one character of it was
        // dropped, the rest must not act as commands: "comments" would open the address bar at
        // its "o" and send "mments" to the search engine.
        let typed = match k.key.code {
            KeyCode::Char(c) if !k.ctrl && !k.alt => Some(c),
            _ => None,
        };
        let now = std::time::Instant::now();
        let typing_on = typed
            .zip(self.dropped_typing)
            .is_some_and(|(c, last)| last.continues(c, now));
        if typing_on || t.loading.is_some() && !t.provisional && !browser_key {
            if let Some(c) = typed {
                self.dropped_typing = Some(Dropped::then(self.dropped_typing, c, now));
                self.status = DROPPED_TYPING.into();
            }
            return Ok(Flow::Next);
        }
        if typed.is_some() {
            self.dropped_typing = None;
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
        if self.page_player().is_some() && !k.ctrl && !k.alt {
            let clip = self.preview.video.as_mut();
            match (k.key.code, clip) {
                (KeyCode::Esc, _) => {
                    self.stop_page_player();
                    self.status = "Video stopped".into();
                    return Ok(Flow::Next);
                }
                (KeyCode::Char(' '), Some(clip)) => {
                    clip.toggle();
                    return Ok(Flow::Next);
                }
                (KeyCode::Left, Some(clip)) => {
                    clip.seek(-5.);
                    return Ok(Flow::Next);
                }
                (KeyCode::Right, Some(clip)) => {
                    clip.seek(5.);
                    return Ok(Flow::Next);
                }
                _ => {}
            }
        }
        let width = terminal.size()?.width as usize;
        let t = &mut self.tabs.list[self.tabs.active];
        match k.key.code {
            KeyCode::Esc if t.popup.is_some() => {
                t.dismiss_popup();
                escape(&self.net.tx, t, width);
                self.status = "Window closed · its text is at the end of the page".into();
            }
            KeyCode::Char('v') => {
                self.panels.video_selected = 0;
                self.mode = Mode::Videos;
            }
            KeyCode::Char('p' | 't') if !k.ctrl => {
                self.status = play(terminal, &mut self.player, place, t, None)?
            }
            KeyCode::Char('P') if !k.ctrl => {
                let link = t.page.links.get(t.link).and_then(|link| match link.video {
                    Some(video) => Some(t.page.videos.get(video)?.target.clone()),
                    None => (link.form.is_none() && !link.click_only).then(|| link.target.clone()),
                });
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
                    t.editor = crate::forms::Editor::new(0);
                    self.mode = Mode::Form;
                }
            }
            KeyCode::Char('s') | KeyCode::F(2) => {
                self.open_settings();
            }
            KeyCode::Char('q') => return Ok(self.request_quit()),
            KeyCode::Char('E') if !k.ctrl => {
                if t.posted_at(t.position) {
                    self.status = "Open an address before restarting in Expanded mode".into();
                } else if self.config.limits.mode == crate::limits::ResourceMode::Expanded {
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
            KeyCode::Char('X') if !k.ctrl => {
                let Some(host) = url::Url::parse(&t.url)
                    .ok()
                    .and_then(|url| url.host_str().map(str::to_owned))
                else {
                    self.status = "Open a page first.".into();
                    return Ok(Flow::Next);
                };
                let mut candidate = self.config.settings.clone();
                let listed = candidate.expanded_sites.contains(&host);
                if listed {
                    candidate.expanded_sites.retain(|site| *site != host);
                } else {
                    candidate.expanded_sites.push(host.clone());
                }
                match crate::config::save(&self.config.path, &candidate) {
                    Ok(()) => {
                        self.config.settings = candidate;
                        crate::admin::set_expanded_sites(&self.config.settings.expanded_sites);
                        self.status = if listed {
                            format!("Standard budget again for {host}")
                        } else {
                            format!("Saved: {host} uses the Expanded budget")
                        };
                        self.intent.pending =
                            Some(PendingNavigation::history(t.url.clone(), t.position));
                    }
                    Err(error) => self.status = format!("Cannot save settings: {error:#}"),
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
                let count = t.page.links.len();
                let step = if k.key.code == KeyCode::Tab {
                    1
                } else {
                    count - 1
                };
                // Under an open window the page's own links are out of reach.
                t.link = (1..=count)
                    .map(|n| (t.link + n * step) % count)
                    .find(|&index| k.viewport.holds(t.page.links[index].line))
                    .unwrap_or(t.link);
                t.scroll = k.viewport.focus_scroll(t.page.links[t.link].line, 0);
            }
            KeyCode::Enter if !t.page.links.is_empty() => self.intent.activation = Some(t.link),
            KeyCode::Char('O' | 'L') if !k.ctrl && !k.alt => {
                let tab = if k.key.code == KeyCode::Char('O') {
                    LinkTab::New
                } else {
                    LinkTab::Current
                };
                self.intent.direct_link = Some((t.link, tab));
            }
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
            // A menu that the page opened.
            KeyCode::Esc if !t.page.layers.is_empty() => {
                escape(&self.net.tx, t, width);
            }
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
            KeyCode::Char('c') if !k.ctrl => {
                let address = t
                    .page
                    .links
                    .get(t.link)
                    .filter(|link| link.form.is_none() && !link.click_only)
                    .and_then(|link| t.link_url(&link.target).ok());
                self.status = match address {
                    Some(address) => {
                        crate::terminal::copy(address.as_str());
                        format!("Link address copied: {address}")
                    }
                    None => "Select a link with Tab before copying its address".into(),
                };
            }
            KeyCode::Char('W') if !k.ctrl => self.export_bookmarks(),
            KeyCode::Char('I') if !k.ctrl => {
                self.mode = Mode::ImportBookmarks;
                self.field.text.clear();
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
                self.remove_bookmark()?;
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
                    if let Some(index) = tab::first_link_from(&t.page, row) {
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
                    home_page(self.db, self.profile)
                } else {
                    bookmarks::page(self.db)?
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
        let Some((address, posted)) = self.tabs.closed.last().cloned() else {
            self.status = "No closed tab to reopen.".into();
            return;
        };
        let mut tab = Tab::home(self.tabs.next_id, self.profile);
        if posted {
            tab.history.push(address.clone());
            tab.show_post_result_unavailable(0);
        }
        if !activate_tab(&self.net.tx, &tab, None, &mut self.status) {
            return;
        }
        self.tabs.closed.pop();
        self.tabs.list.push(tab);
        self.tabs.next_id += 1;
        self.tabs.active = self.tabs.list.len() - 1;
        if !posted {
            self.intent.pending = Some(PendingNavigation::address(address));
        }
    }
}

/// Lets the page close what it has open. A page without scripts has nothing to tell.
fn escape(tx: &mpsc::SyncSender<Request>, tab: &mut Tab, width: usize) {
    let command = crate::protocol::Command::Event {
        target: 0,
        kind: "escape".into(),
        value: None,
        width,
    };
    send_command(tx, tab, command, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_stays_dropped_and_a_held_key_works_again() {
        let now = std::time::Instant::now();
        let after = |text: &str| {
            text.chars()
                .fold(None, |d, c| Some(Dropped::then(d, c, now)))
        };
        assert!(after("com").unwrap().continues('m', now));
        assert!(after("co").unwrap().continues('q', now));
        assert!(!after("jj").unwrap().continues('j', now));
        assert!(!after("co").unwrap().continues('m', now + TYPING_PAUSE));
    }
}
