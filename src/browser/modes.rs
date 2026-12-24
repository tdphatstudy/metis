use super::draw;
use super::*;

impl<'a> App<'a> {
    pub(super) fn image_view_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        if self.mode == Mode::ImageView {
            if matches!(k.key.code, KeyCode::Esc | KeyCode::Char('q')) {
                self.preview.token = self.preview.token.wrapping_add(1);
                self.preview.loading = false;
                self.mode = Mode::Images;
                if !self.tabs.list[self.tabs.active].page.url.is_empty() {
                    self.tabs.list[self.tabs.active].reflow = Some(terminal.size()?.width as usize);
                }
            }
            return Ok(Flow::Next);
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn images_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        if self.mode == Mode::Images {
            match k.key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Browse,
                KeyCode::Up | KeyCode::Char('k') => {
                    self.panels.image_selected = self.panels.image_selected.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.panels.image_selected = (self.panels.image_selected + 1).min(
                        self.tabs.list[self.tabs.active]
                            .page
                            .images
                            .len()
                            .saturating_sub(1),
                    )
                }
                KeyCode::Enter => {
                    let tab = &mut self.tabs.list[self.tabs.active];
                    if let Some(image) = tab.page.images.get(self.panels.image_selected) {
                        let target = url::Url::parse(if tab.page.base_url.is_empty() {
                            &tab.url
                        } else {
                            &tab.page.base_url
                        })
                        .and_then(|base| base.join(&image.target));
                        match target {
                            Ok(target) => {
                                self.preview.token = self.preview.token.wrapping_add(1);
                                let size = terminal.size()?;
                                if request_media(
                                    &self.net.tx,
                                    tab,
                                    Task::PreviewImage {
                                        token: self.preview.token,
                                    },
                                    target.to_string(),
                                    size.width as usize,
                                    size.height.saturating_sub(draw::CHROME_ROWS + 1) as usize,
                                ) {
                                    self.preview.loading = true;
                                    self.preview.frame = None;
                                    self.mode = Mode::ImageView;
                                }
                            }
                            Err(error) => self.status = format!("Invalid image URL: {error}"),
                        }
                    }
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn videos_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        let (_, _, place) = self.video_context(k.key.code);
        if self.mode == Mode::Videos {
            match k.key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Browse,
                KeyCode::Up | KeyCode::Char('k') => {
                    self.panels.video_selected = self.panels.video_selected.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.panels.video_selected = (self.panels.video_selected + 1).min(
                        self.tabs.list[self.tabs.active]
                            .page
                            .videos
                            .len()
                            .saturating_sub(1),
                    )
                }
                KeyCode::Enter => {
                    let tab = &mut self.tabs.list[self.tabs.active];
                    if let Some(image) = tab.page.videos.get(self.panels.video_selected) {
                        let target = url::Url::parse(if tab.page.base_url.is_empty() {
                            &tab.url
                        } else {
                            &tab.page.base_url
                        })
                        .and_then(|base| base.join(&image.target));
                        match target {
                            Ok(target) => {
                                self.preview.token = self.preview.token.wrapping_add(1);
                                let size = terminal.size()?;
                                if request_media(
                                    &self.net.tx,
                                    tab,
                                    Task::PreviewVideo {
                                        token: self.preview.token,
                                    },
                                    target.to_string(),
                                    size.width as usize,
                                    size.height.saturating_sub(draw::CHROME_ROWS + 1) as usize,
                                ) {
                                    self.preview.loading = true;
                                    self.preview.video = None;
                                    self.preview.video_url = target.to_string();
                                    self.mode = Mode::VideoView;
                                }
                            }
                            Err(error) => self.status = format!("Invalid video URL: {error}"),
                        }
                    }
                }
                KeyCode::Char('p' | 't') => {
                    let tab = &self.tabs.list[self.tabs.active];
                    let target = tab
                        .page
                        .videos
                        .get(self.panels.video_selected)
                        .map(|v| v.target.as_str());
                    self.status = play(terminal, &mut self.player, place, tab, target)?;
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn video_view_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        let (_, _, place) = self.video_context(k.key.code);
        if self.mode == Mode::VideoView {
            match k.key.code {
                KeyCode::Char('p' | 't') if !self.preview.video_url.is_empty() => {
                    // One player at a time: the silent preview stops.
                    if let Some(video) = &mut self.preview.video {
                        video.pause();
                    }
                    self.status = play(
                        terminal,
                        &mut self.player,
                        place,
                        &self.tabs.list[self.tabs.active],
                        Some(&self.preview.video_url),
                    )?;
                }
                KeyCode::Esc | KeyCode::Char('q') => {
                    self.preview.token = self.preview.token.wrapping_add(1);
                    self.preview.loading = false;
                    self.preview.video = None;
                    self.mode = Mode::Videos;
                    self.tabs.list[self.tabs.active].reflow = Some(terminal.size()?.width as usize);
                }
                KeyCode::Char(' ') => {
                    if let Some(video) = &mut self.preview.video {
                        video.toggle();
                    }
                }
                KeyCode::Left => {
                    if let Some(video) = &mut self.preview.video {
                        video.seek(-5.);
                    }
                }
                KeyCode::Right => {
                    if let Some(video) = &mut self.preview.video {
                        video.seek(5.);
                    }
                }
                KeyCode::Home => {
                    if let Some(video) = &mut self.preview.video {
                        video.seek(-3600.);
                    }
                }
                KeyCode::Char('D') if !self.preview.video_url.is_empty() => {
                    match self.downloads.handle.start(
                        &self.preview.video_url,
                        Some(&self.tabs.list[self.tabs.active].url),
                    ) {
                        Ok(id) => {
                            self.status = format!("Download #{id} queued");
                            self.downloads.back = Mode::Videos;
                            self.mode = Mode::Downloads;
                            self.downloads.selected = 0;
                        }
                        Err(error) => self.status = format!("Cannot start download: {error:#}"),
                    }
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn downloads_keys(&mut self, k: &Ctx) -> Result<Flow> {
        let download_rows = self.downloads.handle.snapshot();
        if self.mode == Mode::Downloads {
            match k.key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.mode = self.downloads.back,
                KeyCode::Down | KeyCode::Char('j') => {
                    self.downloads.selected =
                        (self.downloads.selected + 1).min(download_rows.len().saturating_sub(1))
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.downloads.selected = self.downloads.selected.saturating_sub(1)
                }
                KeyCode::Char('c') => {
                    if let Some(job) = download_rows.get(self.downloads.selected) {
                        self.downloads.handle.cancel(job.id);
                    }
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn history_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        if self.mode == Mode::History {
            match k.key.code {
                KeyCode::Esc => {
                    if self.panels.history.filter.is_empty() {
                        self.mode = self.panels.history_back;
                    } else {
                        self.panels.history.filter.clear();
                        self.panels.history.refilter(self.db)?;
                        self.panels.history.notice = "Filter cleared · Esc closes history".into();
                    }
                }
                KeyCode::Char('u') if k.ctrl => {
                    self.panels.history.filter.clear();
                    self.panels.history.refilter(self.db)?;
                }
                KeyCode::Backspace => {
                    crate::input::backspace(&mut self.panels.history.filter);
                    self.panels.history.refilter(self.db)?;
                }
                KeyCode::Up | KeyCode::BackTab => {
                    self.panels.history.selected = self.panels.history.selected.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Tab => {
                    self.panels.history.selected = (self.panels.history.selected + 1)
                        .min(self.panels.history.rows.len().saturating_sub(1))
                }
                KeyCode::Home => self.panels.history.selected = 0,
                KeyCode::End => {
                    self.panels.history.selected = self.panels.history.rows.len().saturating_sub(1)
                }
                KeyCode::PageUp => {
                    self.panels.history.selected = self.panels.history.selected.saturating_sub(
                        self.panels.history.visible_rows(
                            terminal.size()?.height.saturating_sub(draw::CHROME_ROWS) as usize,
                        ),
                    )
                }
                KeyCode::PageDown => {
                    self.panels.history.selected = (self.panels.history.selected
                        + self.panels.history.visible_rows(
                            terminal.size()?.height.saturating_sub(draw::CHROME_ROWS) as usize,
                        ))
                    .min(self.panels.history.rows.len().saturating_sub(1))
                }
                KeyCode::Delete
                    if !k.ctrl && !k.alt && !k.key.modifiers.contains(KeyModifiers::SHIFT) =>
                {
                    self.panels.history.delete_selected(self.db)?
                }
                KeyCode::F(5) => self.panels.history.refresh(self.db)?,
                KeyCode::Enter => {
                    if let Some(row) = self.panels.history.rows.get(self.panels.history.selected) {
                        self.intent.pending = Some(PendingNavigation::address(row.url.clone()));
                        self.mode = Mode::Browse;
                    }
                }
                KeyCode::Char(c) if !k.ctrl && !k.alt => {
                    crate::input::append(&mut self.panels.history.filter, &c.to_string(), 512);
                    self.panels.history.refilter(self.db)?;
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn form_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        if self.mode == Mode::Form {
            let t = &mut self.tabs.list[self.tabs.active];
            let previous_form = self.editor.form;
            let before: std::collections::BTreeMap<_, _> = t
                .page
                .forms
                .get(self.editor.form)
                .map(|f| f.updates())
                .unwrap_or_default()
                .into_iter()
                .map(|f| (f.target, f))
                .collect();
            let outcome = self.editor.key(k.key, &mut t.page.forms);
            for update in t
                .page
                .forms
                .get(self.editor.form)
                .map(|f| f.updates())
                .unwrap_or_default()
            {
                if previous_form == self.editor.form && before.get(&update.target) != Some(&update)
                {
                    t.dirty_fields.insert(update.target, update);
                }
            }
            match outcome {
                crate::forms::Outcome::Cancel => self.mode = Mode::Browse,
                crate::forms::Outcome::Continue => {}
                crate::forms::Outcome::Submit => {
                    if let Some(form) = t.page.forms.get(self.editor.form) {
                        match resolve_form(&t.url, &t.page, &form.action) {
                            Ok(target) => {
                                let submission = crate::network::Submission {
                                    source: t.url.clone(),
                                    method: form.method.clone(),
                                    fields: form.params(),
                                };
                                let node = form.node_id;
                                let fields = form.updates();
                                if let Some(node) = node {
                                    let width = terminal.size()?.width as usize;
                                    if send_command(
                                        &self.net.tx,
                                        t,
                                        crate::protocol::Command::Fields {
                                            fields,
                                            submit: Some(node),
                                            width,
                                        },
                                        Some(After::Submit(
                                            target.to_string(),
                                            submission,
                                            Some(node),
                                        )),
                                    ) {
                                        self.mode = Mode::Browse;
                                    } else {
                                        self.editor.message =
                                            "Request queue full; try again".into();
                                    }
                                } else {
                                    t.deferred =
                                        Some(After::Submit(target.to_string(), submission, None));
                                    self.mode = Mode::Browse;
                                }
                            }
                            Err(_) => self.editor.message = "Invalid form action URL".into(),
                        }
                    }
                }
            }
            return Ok(Flow::Next);
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn settings_keys(&mut self, k: &Ctx) -> Result<Flow> {
        let confirmed_clear = std::mem::take(&mut self.config.confirm_clear_cookies);
        if self.mode == Mode::Settings {
            match k.key.code {
                KeyCode::Enter if self.config.row == 8 => {
                    if confirmed_clear {
                        self.status = match self.net.cookies.clear(self.db) {
                            Ok(()) => "Cookies cleared".into(),
                            Err(e) => format!("Cookies were not cleared: {e:#}"),
                        };
                    } else {
                        self.config.confirm_clear_cookies = true;
                    }
                }
                KeyCode::Esc => self.mode = Mode::Browse,
                KeyCode::Up | KeyCode::Char('k') => {
                    self.config.row = self.config.row.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.config.row = (self.config.row + 1).min(9)
                }
                KeyCode::Enter => {
                    match self.config.row {
                        0 | 1 | 6 => {
                            self.mode = Mode::SettingValue;
                            self.field.text = if self.config.row == 0 {
                                self.config.settings.homepage.clone()
                            } else if self.config.row == 1 {
                                self.config.settings.search_url.clone()
                            } else {
                                self.config.settings.suggestion_url.clone()
                            };
                        }
                        2 => {
                            self.config.settings.theme = match self.config.settings.theme {
                                crate::config::Theme::Auto => crate::config::Theme::Dark,
                                crate::config::Theme::Dark => crate::config::Theme::Light,
                                crate::config::Theme::Light => crate::config::Theme::Monochrome,
                                crate::config::Theme::Monochrome => crate::config::Theme::Auto,
                            };
                        }
                        3 => {
                            self.config.settings.ascii_borders = !self.config.settings.ascii_borders
                        }
                        4 => self.config.settings.javascript = !self.config.settings.javascript,
                        5 => {
                            self.config.settings.search_suggestions =
                                !self.config.settings.search_suggestions
                        }
                        7 => {
                            let next = if self.config.settings.limits.mode
                                == crate::limits::ResourceMode::Standard
                            {
                                crate::limits::ResourceMode::Expanded
                            } else {
                                crate::limits::ResourceMode::Standard
                            };
                            let max_tabs = self.config.settings.limits.max_tabs;
                            self.config.settings.limits = crate::limits::Limits::for_mode(next);
                            self.config.settings.limits.max_tabs = max_tabs;
                        }
                        9 => {
                            self.config.settings.mouse = !self.config.settings.mouse;
                            crate::terminal::set_mouse(self.config.settings.mouse);
                        }
                        _ => {}
                    }
                    if self.mode == Mode::Settings {
                        self.status =
                            match crate::config::save(&self.config.path, &self.config.settings) {
                                Ok(()) if self.config.row == 7 => {
                                    "Resource preset saved; reopen this profile to apply".into()
                                }
                                Ok(()) => "Settings saved".into(),
                                Err(e) => e.to_string(),
                            };
                    }
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn text_mode_keys(&mut self, k: &Ctx) -> Result<Flow> {
        if self.mode != Mode::Browse {
            match k.key.code {
                KeyCode::Down if self.mode == Mode::Address && !self.suggest.items.is_empty() => {
                    self.suggest.selected = Some(
                        self.suggest
                            .selected
                            .map_or(0, |i| (i + 1).min(self.suggest.items.len() - 1)),
                    );
                }
                KeyCode::Up if self.mode == Mode::Address => {
                    self.suggest.selected = self.suggest.selected.and_then(|i| i.checked_sub(1));
                }
                KeyCode::Tab if self.mode == Mode::Address => {
                    if let Some((_, target)) = self
                        .suggest
                        .selected
                        .and_then(|i| self.suggest.items.get(i))
                    {
                        self.field.text = target.clone();
                        self.field.caret = 0;
                    }
                }
                KeyCode::Esc => {
                    self.mode = if self.mode == Mode::SettingValue {
                        Mode::Settings
                    } else {
                        Mode::Browse
                    }
                }
                KeyCode::Left if self.mode == Mode::Address && !k.alt => {
                    self.field.caret = if std::mem::take(&mut self.field.selected) {
                        self.field.text.len()
                    } else {
                        crate::input::left(&self.field.text, self.field.caret)
                    };
                }
                KeyCode::Right if self.mode == Mode::Address && !k.alt => {
                    self.field.caret = if std::mem::take(&mut self.field.selected) {
                        0
                    } else {
                        crate::input::right(&self.field.text, self.field.caret)
                    };
                }
                KeyCode::Home if self.mode == Mode::Address => {
                    self.field.selected = false;
                    self.field.caret = self.field.text.len();
                }
                KeyCode::End if self.mode == Mode::Address => {
                    self.field.selected = false;
                    self.field.caret = 0;
                }
                KeyCode::Delete if self.mode == Mode::Address => {
                    if std::mem::take(&mut self.field.selected) {
                        self.field.text.clear();
                        self.field.caret = 0;
                    } else {
                        self.field.caret =
                            crate::input::delete_at(&mut self.field.text, self.field.caret);
                    }
                }
                KeyCode::Backspace => {
                    if self.mode == Mode::Address {
                        if std::mem::take(&mut self.field.selected) {
                            self.field.text.clear();
                            self.field.caret = 0;
                        } else {
                            self.field.caret =
                                crate::input::backspace_at(&mut self.field.text, self.field.caret);
                        }
                    } else {
                        crate::input::backspace(&mut self.field.text);
                    }
                }
                KeyCode::Enter | KeyCode::Char('O') if self.mode == Mode::Hints => {
                    match self
                        .field
                        .text
                        .parse::<usize>()
                        .ok()
                        .and_then(|n| n.checked_sub(1))
                    {
                        Some(index) if k.key.code == KeyCode::Char('O') => {
                            self.intent.open_new = Some(index)
                        }
                        Some(index) => self.intent.activation = Some(index),
                        None => self.status = "Enter a valid link number".into(),
                    }
                    self.mode = Mode::Browse;
                }
                KeyCode::Char('u')
                    if k.ctrl
                        && matches!(
                            self.mode,
                            Mode::Address
                                | Mode::Find
                                | Mode::SettingValue
                                | Mode::Hints
                                | Mode::Rename
                        ) =>
                {
                    self.field.text.clear();
                    self.field.caret = 0;
                    self.field.selected = false;
                }
                KeyCode::Char(c) if !k.ctrl && !k.alt => {
                    if self.mode == Mode::Address {
                        if std::mem::take(&mut self.field.selected) {
                            self.field.text.clear();
                            self.field.caret = 0;
                        }
                        self.field.caret = crate::input::insert(
                            &mut self.field.text,
                            self.field.caret,
                            c.encode_utf8(&mut [0; 4]),
                        );
                    } else {
                        crate::input::append(
                            &mut self.field.text,
                            c.encode_utf8(&mut [0; 4]),
                            8192,
                        );
                    }
                }
                KeyCode::Enter => {
                    if self.mode == Mode::SettingValue {
                        let mut candidate = self.config.settings.clone();
                        if self.config.row == 0 {
                            candidate.homepage = self.field.text.clone();
                        } else if self.config.row == 1 {
                            candidate.search_url = self.field.text.clone();
                        } else {
                            candidate.suggestion_url = self.field.text.clone();
                        }
                        match crate::config::save(&self.config.path, &candidate) {
                            Ok(()) => {
                                self.config.settings = candidate;
                                self.mode = Mode::Settings;
                                self.status = "Settings saved".into();
                            }
                            Err(e) => self.status = e.to_string(),
                        }
                    } else if self.mode == Mode::Rename {
                        self.rename_bookmark()?;
                    } else if self.mode == Mode::Address {
                        self.intent.pending = Some(PendingNavigation::address(
                            self.suggest
                                .selected
                                .and_then(|i| self.suggest.items.get(i))
                                .map(|(_, target)| target.clone())
                                .unwrap_or_else(|| self.field.text.clone()),
                        ));
                    } else {
                        let tab = &mut self.tabs.list[self.tabs.active];
                        tab.search.query.clone_from(&self.field.text);
                        tab.find(*k.viewport, Step::Here, &mut self.status);
                        self.mode = Mode::Browse;
                    }
                }
                _ => {}
            }
            return Ok(Flow::Next);
        }
        Ok(Flow::Proceed)
    }
}

impl<'a> App<'a> {
    /// Give the selected bookmark the typed name; an empty one returns to the page's title.
    fn rename_bookmark(&mut self) -> Result<()> {
        let tab = &mut self.tabs.list[self.tabs.active];
        if let Some(link) = tab.page.links.get(tab.link) {
            let name = self.field.text.trim();
            if name.is_empty() {
                self.db.execute(
                    "DELETE FROM bookmark_names WHERE url=?1",
                    params![link.target],
                )?;
            } else {
                self.db.execute(
                    "INSERT OR REPLACE INTO bookmark_names VALUES(?1,?2)",
                    params![link.target, name],
                )?;
            }
            let selected = tab.link;
            tab.set_page(bookmarks(self.db)?);
            tab.link = selected;
            self.status = "Bookmark renamed.".into();
        }
        self.mode = Mode::Browse;
        Ok(())
    }
}
