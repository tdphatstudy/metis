use super::*;

impl<'a> App<'a> {
    pub(super) fn housekeeping(&mut self) -> Result<Flow> {
        self.video_selected = self
            .video_selected
            .min(self.tabs[self.active].page.videos.len().saturating_sub(1));
        if let Some(message) = self.player.failure() {
            self.status = message;
        }
        if self.mode != Mode::VideoView {
            self.preview_video = None;
        }
        if self.preview_loading && !matches!(self.mode, Mode::VideoView | Mode::ImageView) {
            self.preview_token = self.preview_token.wrapping_add(1);
            self.preview_loading = false;
        }
        self.image_selected = self
            .image_selected
            .min(self.tabs[self.active].page.images.len().saturating_sub(1));
        self.active_id = self.tabs[self.active].id;
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            if index != self.active || self.mode != Mode::Browse {
                if let Some(video) = &mut tab.video {
                    video.pause();
                }
            }
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn drain_responses<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> Result<Flow> {
        while let Ok(r) = self.responses.try_recv() {
            if r.video.is_some()
                && r.preview.is_none_or(|token| token == self.preview_token)
                && self
                    .tabs
                    .iter()
                    .any(|tab| tab.id == r.id && tab.generation == r.generation)
            {
                // At most one decoded clip is retained across tabs.
                for tab in &mut self.tabs {
                    if tab.id != r.id && tab.video.take().is_some() {
                        tab.content_width = None;
                        tab.page.lines = vec![
                            "Preview cache released to limit memory. Press r to reload this video."
                                .into(),
                        ];
                    }
                }
            }
            // Request accounting spans navigation generations. A stale reply must
            // still release its slot, while its page/state remains ignored.
            if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == r.id) {
                tab.outstanding = tab.outstanding.saturating_sub(1);
                tab.busy = tab.outstanding > 0;
            }
            if let Some(t) = self
                .tabs
                .iter_mut()
                .find(|t| t.id == r.id && t.generation == r.generation)
            {
                // The editor may also be underneath the Downloads or History overlay.
                if t.id == self.active_id {
                    if r.navigation
                        || r.result
                            .as_ref()
                            .is_ok_and(|reply| reply.commits.iter().any(|c| !c.same_document))
                    {
                        self.editor.invalidate();
                        self.control = None;
                    } else if let Ok(reply) = &r.result {
                        if let Some(page) = &reply.page {
                            self.editor.refresh(&t.page.forms, &page.forms);
                            if self.control.as_ref().is_some_and(|edit| {
                                !page.controls.iter().any(|field| edit.matches(field))
                            }) {
                                self.control = None;
                            }
                        }
                    }
                }
                match r.result {
                    Ok(mut reply) => {
                        {
                            for commit in &reply.commits {
                                if commit.kind == crate::protocol::NavigationKind::Assign
                                    && commit.url != t.url
                                {
                                    if !t.history.is_empty() {
                                        t.history.truncate(t.position + 1);
                                    }
                                    t.history.push(commit.url.clone());
                                    t.position = t.history.len() - 1;
                                } else if let Some(entry) = t.history.get_mut(t.position) {
                                    *entry = commit.url.clone();
                                }
                                t.url = commit.url.clone();
                                if !commit.same_document {
                                    t.search.reset_cursor();
                                    t.scroll = 0;
                                    t.horizontal = 0;
                                    t.link = 0;
                                    t.dirty_fields.clear();
                                }
                            }
                        }
                        let returned_frame = reply.frame.take();
                        if let Some(token) = r.preview {
                            if token == self.preview_token && t.id == self.active_id {
                                self.preview_loading = false;
                                if let Some(clip) = r.video {
                                    self.preview_video = Some(crate::video::Playback::new(clip));
                                    self.mode = Mode::VideoView;
                                    self.status = "Video ready · Esc returns".into();
                                } else if let Some(frame) = returned_frame {
                                    self.preview_frame = Some(frame);
                                    self.mode = Mode::ImageView;
                                    self.status = "Image ready · Esc returns".into();
                                }
                            }
                            continue;
                        }
                        if !r.navigation && returned_frame.is_some() {
                            t.image = returned_frame;
                            continue;
                        }
                        if let Some(id) = r.download {
                            if let Some(page) = reply.page.take() {
                                if r.navigation {
                                    t.accept(r.generation, Ok(page));
                                } else {
                                    t.set_page(page);
                                }
                            }
                            t.loading = None;
                            t.rollback_navigation();
                            if t.id == self.active_id {
                                self.status = format!("Download #{id} queued · F7 downloads");
                                self.downloads_return = if t.url.is_empty() {
                                    Mode::Address
                                } else {
                                    Mode::Browse
                                };
                                self.mode = Mode::Downloads;
                                self.download_selected = 0;
                            }
                            continue;
                        }
                        for field in r.acknowledged {
                            if t.dirty_fields.get(&field.target) == Some(&field) {
                                t.dirty_fields.remove(&field.target);
                            }
                        }
                        let mut after = r.after;
                        if let Some(mut page) = reply.page {
                            let mut blocked_submit = false;
                            if let Some(After::Submit(target, submission, Some(node))) = &mut after
                            {
                                if let Some(form) =
                                    page.forms.iter().find(|f| f.node_id == Some(*node))
                                {
                                    blocked_submit = !form.supported;
                                    submission.fields = form.params();
                                    submission.method = form.method.clone();
                                    if let Ok(url) = resolve_form(&t.url, &page, &form.action) {
                                        *target = url.to_string();
                                    } else {
                                        blocked_submit = true;
                                    }
                                } else {
                                    after = None;
                                }
                            }
                            if blocked_submit {
                                after = None;
                                self.status = "Form action blocked or unsupported".into();
                            }
                            for form in &mut page.forms {
                                for field in &mut form.fields {
                                    if let Some(update) =
                                        field.node_id.and_then(|id| t.dirty_fields.get(&id))
                                    {
                                        field.value = update.value.clone();
                                        if let Some(checked) = update.checked {
                                            field.checked = checked;
                                        }
                                    }
                                }
                            }

                            // A reflow or script refresh must not wipe a message the reader is
                            // looking at (a refused action, a player notice); only a navigation, or
                            // a status that is itself about loading, is replaced by the new one.
                            let load_status = self.status.is_empty()
                                || self.status.starts_with("Loading")
                                || self.status.starts_with("Loaded")
                                || self.status.starts_with("HTTP ");
                            if t.id == self.active_id
                                && !blocked_submit
                                && (r.navigation || load_status)
                            {
                                self.status = if let Some(warning) = page
                                    .warnings
                                    .iter()
                                    .rev()
                                    .find(|warning| warning.starts_with("Navigation blocked:"))
                                {
                                    warning.clone()
                                } else if let Some(status) = r.document_error {
                                    format!("HTTP {status} · F8 details")
                                } else if view::player_refused(&page.lines) {
                                    "The page's own video player cannot run in Metis · p plays this page in mpv, t in this terminal"
                                        .into()
                                } else if page.warnings.is_empty() {
                                    "Loaded".into()
                                } else if self.effective_limits.mode
                                    == crate::limits::ResourceMode::Standard
                                    && view::needs_more_resources(&page.warnings)
                                {
                                    format!(
                                        "Loaded · {} warnings · over the Standard budget: E reopens in Expanded mode · F8 details",
                                        page.warnings.len()
                                    )
                                } else {
                                    format!(
                                        "Loaded · {} warnings · F8 details",
                                        page.warnings.len()
                                    )
                                };
                            }
                            if r.navigation {
                                self.db.execute("INSERT INTO page_metadata VALUES(?1,?2) ON CONFLICT(url) DO UPDATE SET title=excluded.title", params![if page.url.is_empty(){&t.url}else{&page.url}, page.title])?;
                                t.accept(r.generation, Ok(page));
                                t.image = returned_frame;
                                t.video = r.video.map(crate::video::Playback::new);
                                self.db.execute(
                                    "INSERT INTO history VALUES(?1,unixepoch())",
                                    params![t.url],
                                )?;
                            } else {
                                if !reply.commits.is_empty() {
                                    self.db.execute("INSERT INTO page_metadata VALUES(?1,?2) ON CONFLICT(url) DO UPDATE SET title=excluded.title",params![t.url,page.title])?;
                                    self.db.execute(
                                        "INSERT INTO history VALUES(?1,unixepoch())",
                                        params![t.url],
                                    )?;
                                }
                                if t.page.reader != page.reader {
                                    t.change_reading_view(page.reader);
                                    // An explicit toggle replaces this with its own status.
                                    if t.id == self.active_id {
                                        self.status = if page.reader {
                                            "Reader mode · R for full page"
                                        } else {
                                            "Reader view unavailable now · full page"
                                        }
                                        .into();
                                    }
                                }
                                t.set_page(page);
                                t.link = t.link.min(t.page.links.len().saturating_sub(1));
                                if let Some((index, line)) = t.page.focus.and_then(|index| {
                                    t.page.links.get(index).map(|link| (index, link.line))
                                }) {
                                    t.link = index;
                                    // Keep the field below its form entry on screen too.
                                    t.scroll = Viewport::new(
                                        &t.page,
                                        terminal.size()?.height.saturating_sub(6),
                                        t.scroll,
                                    )
                                    .focus_scroll(line, FOCUS_CONTEXT);
                                }
                            }
                        }
                        if !reply.prevented && after.is_some() {
                            t.deferred = after;
                        }
                    }
                    Err(error) => {
                        if let Some(token) = r.preview {
                            if token == self.preview_token && t.id == self.active_id {
                                self.preview_loading = false;
                                self.preview_frame = None;
                                self.status = format!(
                                    "{} preview failed: {error}",
                                    if r.video_preview { "Video" } else { "Image" }
                                );
                                self.mode = if r.video_preview {
                                    Mode::Videos
                                } else {
                                    Mode::Images
                                };
                            }
                            continue;
                        }
                        t.page.has_timers = false;
                        t.dirty_fields.clear();
                        if r.navigation {
                            t.accept(r.generation, Err(error.clone()));
                        }
                        if t.id == self.active_id {
                            self.status = match view::explain(&error) {
                                Some(plain) if r.navigation => {
                                    format!("Unable to load page: {plain}")
                                }
                                _ => error,
                            };
                        }
                    }
                }
            }
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn advance<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> Result<Flow> {
        if let Some(index) = self.open_new.take() {
            let t = &self.tabs[self.active];
            match t.page.links.get(index) {
                Some(link)
                    if link.form.is_none()
                        && !link.click_only
                        && link.download.is_none()
                        && !link.target.is_empty() =>
                {
                    let target = t
                        .link_url(&link.target)
                        .ok()
                        .and_then(|target| crate::normalize_address(target.as_str()).ok());
                    match target {
                        None => self.status = "This link cannot be opened in a tab.".into(),
                        Some(_) if self.tabs.len() == self.effective_limits.max_tabs => {
                            self.status = format!(
                                "Maximum {} tabs for this profile.",
                                self.effective_limits.max_tabs
                            );
                        }
                        Some(target) => {
                            let source = t.url.clone();
                            let new_tab = Tab::home(self.next_id, self.profile);
                            if activate_tab(&self.tx, &new_tab, None, &mut self.status) {
                                self.tabs.push(new_tab);
                                self.next_id += 1;
                                self.active = self.tabs.len() - 1;
                                self.pending = Some(PendingNavigation::link(target, source));
                            }
                        }
                    }
                }
                Some(_) => self.status = "Only plain links open in a new tab.".into(),
                None => self.status = "Link number is not on this page".into(),
            }
        }
        if let Some(index) = self.activation.take() {
            let t = &mut self.tabs[self.active];
            if let Some(link) = t.page.links.get(index) {
                t.link = index;
                if let Some((id, field)) = link.node_id.filter(|_| link.click_only).and_then(|id| {
                    t.page
                        .controls
                        .iter()
                        .find(|f| f.node_id == Some(id))
                        .map(|f| (id, f))
                }) {
                    let edit = control::Control::new(id, field);
                    if matches!(field.kind.as_str(), "checkbox" | "radio") {
                        if !send_command(
                            &self.tx,
                            t,
                            edit.command(terminal.size()?.width as usize),
                            None,
                        ) {
                            self.status = "Request queue full; try again".into();
                        }
                    } else {
                        self.control = Some(edit);
                        self.mode = Mode::Control;
                    }
                } else if let Some(form) = link.form {
                    if t.page.csp {
                        self.status = "Form blocked by page security policy".into();
                    } else {
                        self.editor = crate::forms::Editor::new(form);
                        self.mode = Mode::Form;
                    }
                } else {
                    let target = t
                        .link_url(&link.target)
                        .map(|u| u.to_string())
                        .unwrap_or_else(|_| link.target.clone());
                    if let Some(node_id) = link.node_id {
                        let same_origin = url::Url::parse(&target)
                            .ok()
                            .zip(url::Url::parse(&t.url).ok())
                            .is_some_and(|(a, b)| a.origin() == b.origin());
                        let after = if link.click_only {
                            None
                        } else if same_origin && link.download.is_some() {
                            Some(After::Download(
                                target,
                                t.url.clone(),
                                link.download.clone().unwrap_or_default(),
                            ))
                        } else {
                            Some(After::Navigate(target, t.url.clone()))
                        };
                        let width = terminal.size()?.width as usize;
                        if !send_command(
                            &self.tx,
                            t,
                            crate::protocol::Command::Event {
                                target: node_id,
                                kind: "click".into(),
                                value: None,
                                width,
                            },
                            after,
                        ) {
                            self.status = "Request queue full; try again".into();
                        }
                    } else if !link.click_only
                        && link.download.is_some()
                        && url::Url::parse(&target)
                            .ok()
                            .zip(url::Url::parse(&t.url).ok())
                            .is_some_and(|(a, b)| a.origin() == b.origin())
                    {
                        t.deferred = Some(After::Download(
                            target,
                            t.url.clone(),
                            link.download.clone().unwrap_or_default(),
                        ));
                    } else if !link.click_only {
                        self.pending = Some(PendingNavigation::link(target, t.url.clone()));
                    }
                }
            } else {
                self.status = "Link number is not on this page".into();
            }
        }
        if let Some(after) = self.tabs[self.active].deferred.take() {
            match after {
                After::Reader(requested) => {
                    self.status = if self.tabs[self.active].page.reader {
                        "Reader mode · R for full page"
                    } else if requested {
                        "No visible main or single article found."
                    } else {
                        "Full page · R for reader mode"
                    }
                    .into();
                }
                After::Download(url, source, hint) => {
                    let page = &self.tabs[self.active].page;
                    if !crate::csp::Policy::new(&self.tabs[self.active].url, &page.policies)
                        .download()
                    {
                        self.status = "Downloads blocked by page sandbox policy".into();
                        return Ok(Flow::Next);
                    }
                    match self.downloads.named(&url, Some(&source), Some(&hint)) {
                        Ok(id) => {
                            self.status = format!("Download #{id} queued");
                            self.downloads_return = Mode::Browse;
                            self.mode = Mode::Downloads;
                            self.download_selected = 0;
                        }
                        Err(error) => self.status = format!("Cannot start download: {error:#}"),
                    }
                }
                After::Navigate(url, source) => {
                    self.pending = Some(PendingNavigation::link(url, source));
                }
                After::Submit(url, submission, _) => {
                    self.pending = Some(PendingNavigation::submit(url, submission));
                }
            }
        }
        if let Some(pending) = self.pending.take() {
            match pending.destination(&self.settings) {
                Ok(url) => {
                    let t = &mut self.tabs[self.active];
                    let initiator = pending
                        .submission
                        .as_ref()
                        .map(|s| s.source.clone())
                        .or(pending.initiator);
                    let progress = loader::Progress::new();
                    match self.tx.try_send(Request {
                        task: Task::Load(progress.clone()),
                        after: None,
                        id: t.id,
                        generation: t.generation + 1,
                        url: url.clone(),
                        width: terminal.size()?.width as usize,
                        height: terminal.size()?.height.saturating_sub(7) as usize,
                        javascript: self.settings.javascript,
                        reader: t.wants_reader(&url, pending.history_index),
                        initiator,
                        submission: pending.submission,
                    }) {
                        Ok(()) => {
                            t.dirty_fields.clear();
                            t.navigate(url, pending.history_index, progress);
                            t.outstanding = 0;
                            t.busy = false;
                            self.status = "Loading…".into();
                        }
                        Err(_) => self.status = "Load queue full; try again.".into(),
                    }
                    self.mode = Mode::Browse;
                }
                Err(e) => self.status = e.to_string(),
            }
        }
        if !self.tabs[self.active].busy
            && self.tabs[self.active].loading.is_none()
            && !self.tabs[self.active].dirty_fields.is_empty()
        {
            let fields = self.tabs[self.active]
                .dirty_fields
                .values()
                .cloned()
                .collect();
            let width = terminal.size()?.width as usize;
            send_command(
                &self.tx,
                &mut self.tabs[self.active],
                crate::protocol::Command::Fields {
                    fields,
                    submit: None,
                    width,
                },
                None,
            );
        }
        if let Some(width) = self.tabs[self.active].reflow {
            if !self.tabs[self.active].busy && self.tabs[self.active].loading.is_none() {
                self.tabs[self.active].reflow = None;
                if self.tabs[self.active].video.is_some() || self.mode == Mode::VideoView {
                    // The native raster scales validated samples to the new viewport.
                } else if self.tabs[self.active].image.is_some() || self.mode == Mode::ImageView {
                    let token = (self.mode == Mode::ImageView).then_some(self.preview_token);
                    let rows = terminal.size()?.height.saturating_sub(7) as usize;
                    request_media(
                        &self.tx,
                        &mut self.tabs[self.active],
                        Task::ResizeImage { preview: token },
                        String::new(),
                        width,
                        rows,
                    );
                } else {
                    send_command(
                        &self.tx,
                        &mut self.tabs[self.active],
                        crate::protocol::Command::Resize {
                            width,
                            rows: Some(terminal.size()?.height.saturating_sub(6) as usize),
                        },
                        None,
                    );
                }
            }
        }
        if self.last_tick.elapsed() >= Duration::from_millis(100)
            && self.tabs[self.active].page.has_timers
        {
            let width = terminal.size()?.width as usize;
            send_command(
                &self.tx,
                &mut self.tabs[self.active],
                crate::protocol::Command::Tick { width },
                None,
            );
            self.last_tick = std::time::Instant::now();
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn update_suggestions(&mut self) -> Result<Flow> {
        let context = (
            self.settings.suggestion_url.clone(),
            self.settings.search_suggestions,
            self.mode == Mode::Address,
        );
        if self.mode != Mode::Address {
            self.address_selected = false;
            self.caret = 0;
        }
        // A prefilled address was not typed, so it is not looked up and is never sent anywhere.
        let typed = if self.address_selected {
            ""
        } else {
            self.input.as_str()
        };
        if typed != self.suggestion_query || context != self.remote_context {
            self.suggestion_query = typed.to_string();
            self.remote_context = context;
            self.remote_generation = self.remote_suggestions.invalidate();
            self.remote_due = (self.mode == Mode::Address
                && self.settings.search_suggestions
                && crate::suggestions::query(typed).is_some())
            .then(|| std::time::Instant::now() + Duration::from_millis(250));
            self.suggestions = address_suggestions(self.db, typed)?;
            self.suggestion_selected = None;
        }
        if self
            .remote_due
            .is_some_and(|due| std::time::Instant::now() >= due)
        {
            if let Some(query) = crate::suggestions::query(typed) {
                if self.remote_suggestions.request(crate::suggestions::Job {
                    generation: self.remote_generation,
                    endpoint: self.settings.suggestion_url.clone(),
                    query,
                }) {
                    self.remote_due = None;
                }
            }
        }
        while let Some(reply) = self.remote_suggestions.poll() {
            if reply.generation == self.remote_generation
                && self.mode == Mode::Address
                && self.settings.search_suggestions
            {
                for phrase in &reply.phrases {
                    if self.suggestions.len() >= 12 {
                        break;
                    }
                    if !self.suggestions.iter().any(|(_, target)| target == phrase) {
                        self.suggestions
                            .push((format!("Search suggestion · {phrase}"), phrase.clone()));
                    }
                }
            }
        }
        Ok(Flow::Proceed)
    }
}
