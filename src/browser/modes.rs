use super::*;

impl<'a> App<'a> {
    pub(super) fn image_view_keys<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        k: &Ctx,
    ) -> Result<Flow> {
        if self.mode == Mode::ImageView {
            if matches!(k.key.code, KeyCode::Esc | KeyCode::Char('q')) {
                self.preview_token = self.preview_token.wrapping_add(1);
                self.preview_loading = false;
                self.mode = Mode::Images;
                if !self.tabs[self.active].page.url.is_empty() {
                    self.tabs[self.active].reflow = Some(terminal.size()?.width as usize);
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
                    self.image_selected = self.image_selected.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.image_selected = (self.image_selected + 1)
                        .min(self.tabs[self.active].page.images.len().saturating_sub(1))
                }
                KeyCode::Enter => {
                    let tab = &mut self.tabs[self.active];
                    if let Some(image) = tab.page.images.get(self.image_selected) {
                        let target = url::Url::parse(if tab.page.base_url.is_empty() {
                            &tab.url
                        } else {
                            &tab.page.base_url
                        })
                        .and_then(|base| base.join(&image.target));
                        match target {
                            Ok(target) => {
                                self.preview_token = self.preview_token.wrapping_add(1);
                                let size = terminal.size()?;
                                if request_media(
                                    &self.tx,
                                    tab,
                                    Task::PreviewImage {
                                        token: self.preview_token,
                                    },
                                    target.to_string(),
                                    size.width as usize,
                                    size.height.saturating_sub(7) as usize,
                                ) {
                                    self.preview_loading = true;
                                    self.preview_frame = None;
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
                    self.video_selected = self.video_selected.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.video_selected = (self.video_selected + 1)
                        .min(self.tabs[self.active].page.videos.len().saturating_sub(1))
                }
                KeyCode::Enter => {
                    let tab = &mut self.tabs[self.active];
                    if let Some(image) = tab.page.videos.get(self.video_selected) {
                        let target = url::Url::parse(if tab.page.base_url.is_empty() {
                            &tab.url
                        } else {
                            &tab.page.base_url
                        })
                        .and_then(|base| base.join(&image.target));
                        match target {
                            Ok(target) => {
                                self.preview_token = self.preview_token.wrapping_add(1);
                                let size = terminal.size()?;
                                if request_media(
                                    &self.tx,
                                    tab,
                                    Task::PreviewVideo {
                                        token: self.preview_token,
                                    },
                                    target.to_string(),
                                    size.width as usize,
                                    size.height.saturating_sub(7) as usize,
                                ) {
                                    self.preview_loading = true;
                                    self.preview_video = None;
                                    self.preview_video_url = target.to_string();
                                    self.mode = Mode::VideoView;
                                }
                            }
                            Err(error) => self.status = format!("Invalid video URL: {error}"),
                        }
                    }
                }
                KeyCode::Char('p' | 't') => {
                    let tab = &self.tabs[self.active];
                    let target = tab
                        .page
                        .videos
                        .get(self.video_selected)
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
                KeyCode::Char('p' | 't') if !self.preview_video_url.is_empty() => {
                    // One player at a time: the silent preview stops.
                    if let Some(video) = &mut self.preview_video {
                        video.pause();
                    }
                    self.status = play(
                        terminal,
                        &mut self.player,
                        place,
                        &self.tabs[self.active],
                        Some(&self.preview_video_url),
                    )?;
                }
                KeyCode::Esc | KeyCode::Char('q') => {
                    self.preview_token = self.preview_token.wrapping_add(1);
                    self.preview_loading = false;
                    self.preview_video = None;
                    self.mode = Mode::Videos;
                    self.tabs[self.active].reflow = Some(terminal.size()?.width as usize);
                }
                KeyCode::Char(' ') => {
                    if let Some(video) = &mut self.preview_video {
                        video.toggle();
                    }
                }
                KeyCode::Left => {
                    if let Some(video) = &mut self.preview_video {
                        video.seek(-5.);
                    }
                }
                KeyCode::Right => {
                    if let Some(video) = &mut self.preview_video {
                        video.seek(5.);
                    }
                }
                KeyCode::Home => {
                    if let Some(video) = &mut self.preview_video {
                        video.seek(-3600.);
                    }
                }
                KeyCode::Char('D') if !self.preview_video_url.is_empty() => {
                    match self
                        .downloads
                        .start(&self.preview_video_url, Some(&self.tabs[self.active].url))
                    {
                        Ok(id) => {
                            self.status = format!("Download #{id} queued");
                            self.downloads_return = Mode::Videos;
                            self.mode = Mode::Downloads;
                            self.download_selected = 0;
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
        let download_rows = self.downloads.snapshot();
        if self.mode == Mode::Downloads {
            match k.key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.mode = self.downloads_return,
                KeyCode::Down | KeyCode::Char('j') => {
                    self.download_selected =
                        (self.download_selected + 1).min(download_rows.len().saturating_sub(1))
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.download_selected = self.download_selected.saturating_sub(1)
                }
                KeyCode::Char('c') => {
                    if let Some(job) = download_rows.get(self.download_selected) {
                        self.downloads.cancel(job.id);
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
                    if self.history.filter.is_empty() {
                        self.mode = self.history_return;
                    } else {
                        self.history.filter.clear();
                        self.history.refilter(self.db)?;
                        self.history.notice = "Filter cleared · Esc closes history".into();
                    }
                }
                KeyCode::Char('u') if k.ctrl => {
                    self.history.filter.clear();
                    self.history.refilter(self.db)?;
                }
                KeyCode::Backspace => {
                    crate::input::backspace(&mut self.history.filter);
                    self.history.refilter(self.db)?;
                }
                KeyCode::Up | KeyCode::BackTab => {
                    self.history.selected = self.history.selected.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Tab => {
                    self.history.selected =
                        (self.history.selected + 1).min(self.history.rows.len().saturating_sub(1))
                }
                KeyCode::Home => self.history.selected = 0,
                KeyCode::End => self.history.selected = self.history.rows.len().saturating_sub(1),
                KeyCode::PageUp => {
                    self.history.selected = self.history.selected.saturating_sub(
                        self.history
                            .visible_rows(terminal.size()?.height.saturating_sub(6) as usize),
                    )
                }
                KeyCode::PageDown => {
                    self.history.selected = (self.history.selected
                        + self
                            .history
                            .visible_rows(terminal.size()?.height.saturating_sub(6) as usize))
                    .min(self.history.rows.len().saturating_sub(1))
                }
                KeyCode::Delete
                    if !k.ctrl && !k.alt && !k.key.modifiers.contains(KeyModifiers::SHIFT) =>
                {
                    self.history.delete_selected(self.db)?
                }
                KeyCode::F(5) => self.history.refresh(self.db)?,
                KeyCode::Enter => {
                    if let Some(row) = self.history.rows.get(self.history.selected) {
                        self.pending = Some(PendingNavigation::address(row.url.clone()));
                        self.mode = Mode::Browse;
                    }
                }
                KeyCode::Char(c) if !k.ctrl && !k.alt => {
                    crate::input::append(&mut self.history.filter, &c.to_string(), 512);
                    self.history.refilter(self.db)?;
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
            let t = &mut self.tabs[self.active];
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
                                        &self.tx,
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
        let confirmed_clear = std::mem::take(&mut self.confirm_clear_cookies);
        if self.mode == Mode::Settings {
            match k.key.code {
                KeyCode::Enter if self.setting_index == 8 => {
                    if confirmed_clear {
                        self.status = match self.cookies.clear(self.db) {
                            Ok(()) => "Cookies cleared".into(),
                            Err(e) => format!("Cookies were not cleared: {e:#}"),
                        };
                    } else {
                        self.confirm_clear_cookies = true;
                    }
                }
                KeyCode::Esc => self.mode = Mode::Browse,
                KeyCode::Up | KeyCode::Char('k') => {
                    self.setting_index = self.setting_index.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.setting_index = (self.setting_index + 1).min(9)
                }
                KeyCode::Enter => {
                    match self.setting_index {
                        0 | 1 | 6 => {
                            self.mode = Mode::SettingValue;
                            self.input = if self.setting_index == 0 {
                                self.settings.homepage.clone()
                            } else if self.setting_index == 1 {
                                self.settings.search_url.clone()
                            } else {
                                self.settings.suggestion_url.clone()
                            };
                        }
                        2 => {
                            self.settings.theme = match self.settings.theme {
                                crate::config::Theme::Auto => crate::config::Theme::Dark,
                                crate::config::Theme::Dark => crate::config::Theme::Light,
                                crate::config::Theme::Light => crate::config::Theme::Monochrome,
                                crate::config::Theme::Monochrome => crate::config::Theme::Auto,
                            };
                        }
                        3 => self.settings.ascii_borders = !self.settings.ascii_borders,
                        4 => self.settings.javascript = !self.settings.javascript,
                        5 => self.settings.search_suggestions = !self.settings.search_suggestions,
                        7 => {
                            let next = if self.settings.limits.mode
                                == crate::limits::ResourceMode::Standard
                            {
                                crate::limits::ResourceMode::Expanded
                            } else {
                                crate::limits::ResourceMode::Standard
                            };
                            let max_tabs = self.settings.limits.max_tabs;
                            self.settings.limits = crate::limits::Limits::for_mode(next);
                            self.settings.limits.max_tabs = max_tabs;
                        }
                        9 => {
                            self.settings.mouse = !self.settings.mouse;
                            crate::terminal::set_mouse(self.settings.mouse);
                        }
                        _ => {}
                    }
                    if self.mode == Mode::Settings {
                        self.status = match crate::config::save(&self.config_path, &self.settings) {
                            Ok(()) if self.setting_index == 7 => {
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
                KeyCode::Down if self.mode == Mode::Address && !self.suggestions.is_empty() => {
                    self.suggestion_selected = Some(
                        self.suggestion_selected
                            .map_or(0, |i| (i + 1).min(self.suggestions.len() - 1)),
                    );
                }
                KeyCode::Up if self.mode == Mode::Address => {
                    self.suggestion_selected =
                        self.suggestion_selected.and_then(|i| i.checked_sub(1));
                }
                KeyCode::Tab if self.mode == Mode::Address => {
                    if let Some((_, target)) = self
                        .suggestion_selected
                        .and_then(|i| self.suggestions.get(i))
                    {
                        self.input = target.clone();
                        self.caret = 0;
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
                    self.caret = if std::mem::take(&mut self.address_selected) {
                        self.input.len()
                    } else {
                        crate::input::left(&self.input, self.caret)
                    };
                }
                KeyCode::Right if self.mode == Mode::Address && !k.alt => {
                    self.caret = if std::mem::take(&mut self.address_selected) {
                        0
                    } else {
                        crate::input::right(&self.input, self.caret)
                    };
                }
                KeyCode::Home if self.mode == Mode::Address => {
                    self.address_selected = false;
                    self.caret = self.input.len();
                }
                KeyCode::End if self.mode == Mode::Address => {
                    self.address_selected = false;
                    self.caret = 0;
                }
                KeyCode::Delete if self.mode == Mode::Address => {
                    if std::mem::take(&mut self.address_selected) {
                        self.input.clear();
                        self.caret = 0;
                    } else {
                        self.caret = crate::input::delete_at(&mut self.input, self.caret);
                    }
                }
                KeyCode::Backspace => {
                    if self.mode == Mode::Address {
                        if std::mem::take(&mut self.address_selected) {
                            self.input.clear();
                            self.caret = 0;
                        } else {
                            self.caret = crate::input::backspace_at(&mut self.input, self.caret);
                        }
                    } else {
                        crate::input::backspace(&mut self.input);
                    }
                }
                KeyCode::Enter | KeyCode::Char('O') if self.mode == Mode::Hints => {
                    match self
                        .input
                        .parse::<usize>()
                        .ok()
                        .and_then(|n| n.checked_sub(1))
                    {
                        Some(index) if k.key.code == KeyCode::Char('O') => {
                            self.open_new = Some(index)
                        }
                        Some(index) => self.activation = Some(index),
                        None => self.status = "Enter a valid link number".into(),
                    }
                    self.mode = Mode::Browse;
                }
                KeyCode::Char(c) if !k.ctrl && !k.alt => {
                    if self.mode == Mode::Address {
                        if std::mem::take(&mut self.address_selected) {
                            self.input.clear();
                            self.caret = 0;
                        }
                        self.caret = crate::input::insert(
                            &mut self.input,
                            self.caret,
                            c.encode_utf8(&mut [0; 4]),
                        );
                    } else {
                        crate::input::append(&mut self.input, c.encode_utf8(&mut [0; 4]), 8192);
                    }
                }
                KeyCode::Enter => {
                    if self.mode == Mode::SettingValue {
                        let mut candidate = self.settings.clone();
                        if self.setting_index == 0 {
                            candidate.homepage = self.input.clone();
                        } else if self.setting_index == 1 {
                            candidate.search_url = self.input.clone();
                        } else {
                            candidate.suggestion_url = self.input.clone();
                        }
                        match crate::config::save(&self.config_path, &candidate) {
                            Ok(()) => {
                                self.settings = candidate;
                                self.mode = Mode::Settings;
                                self.status = "Settings saved".into();
                            }
                            Err(e) => self.status = e.to_string(),
                        }
                    } else if self.mode == Mode::Address {
                        self.pending = Some(PendingNavigation::address(
                            self.suggestion_selected
                                .and_then(|i| self.suggestions.get(i))
                                .map(|(_, target)| target.clone())
                                .unwrap_or_else(|| self.input.clone()),
                        ));
                    } else {
                        let tab = &mut self.tabs[self.active];
                        tab.search.query.clone_from(&self.input);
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
