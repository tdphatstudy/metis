use super::draw;
use super::*;

impl<'a> App<'a> {
    pub(super) fn housekeeping(&mut self) -> Result<Flow> {
        if self.mode != Mode::Upload {
            self.upload = None;
        }
        if self.mode != Mode::SignIn {
            self.sign_in = None;
        }
        self.panels.video_selected = self.panels.video_selected.min(
            self.tabs.list[self.tabs.active]
                .page
                .videos
                .len()
                .saturating_sub(1),
        );
        if let Some(message) = self.player.failure() {
            self.status = message;
        }
        if self.preview.place.is_some() && self.page_player().is_none() {
            self.stop_page_player();
        }
        let in_page = self.preview.place.is_some();
        if in_page && self.mode != Mode::Browse {
            if let Some(video) = &mut self.preview.video {
                video.pause();
            }
        }
        if self.mode != Mode::VideoView && !in_page {
            self.preview.video = None;
        }
        if self.preview.loading
            && !in_page
            && !matches!(self.mode, Mode::VideoView | Mode::ImageView)
        {
            self.preview.token = self.preview.token.wrapping_add(1);
            self.preview.loading = false;
        }
        self.panels.image_selected = self.panels.image_selected.min(
            self.tabs.list[self.tabs.active]
                .page
                .images
                .len()
                .saturating_sub(1),
        );
        self.tabs.focused_id = self.tabs.list[self.tabs.active].id;
        for tab in &mut self.tabs.list {
            if let Some((url, title)) = tab.unrecorded.take() {
                self.db.execute("INSERT INTO page_metadata VALUES(?1,?2) ON CONFLICT(url) DO UPDATE SET title=excluded.title", params![url, title])?;
                self.db
                    .execute("INSERT INTO history VALUES(?1,unixepoch())", params![url])?;
            }
        }
        self.save_session();
        // The downloads that were in the way may have finished meanwhile.
        if self.downloads.confirm_quit
            && !self
                .downloads
                .handle
                .snapshot()
                .iter()
                .any(|job| job.active())
        {
            self.downloads.confirm_quit = false;
        }
        for (index, tab) in self.tabs.list.iter_mut().enumerate() {
            if index != self.tabs.active || self.mode != Mode::Browse {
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
        while let Ok(r) = self.net.responses.try_recv() {
            self.net.page_changes = self.net.page_changes.wrapping_add(1);
            if r.video.is_some()
                && r.preview.is_none_or(|token| token == self.preview.token)
                && self
                    .tabs
                    .list
                    .iter()
                    .any(|tab| tab.id == r.id && tab.generation == r.generation)
            {
                // At most one decoded clip is retained across tabs.
                for tab in &mut self.tabs.list {
                    if tab.id != r.id && tab.video.take().is_some() {
                        tab.content_width = None;
                        tab.page.lines = vec![
                            "Preview cache released to limit memory. Press r to reload this video."
                                .into(),
                        ];
                    }
                }
            }
            if let Some(delivery) = r.picture {
                self.accept_picture(delivery);
                continue;
            }
            if r.provisional {
                // The load is still running: nothing is recorded and no request is over.
                if let (Some(tab), Ok(reply)) = (
                    self.tabs
                        .list
                        .iter_mut()
                        .find(|tab| tab.id == r.id && tab.generation == r.generation),
                    r.result,
                ) {
                    if let Some(page) = reply.page {
                        tab.show_preview(page);
                    }
                }
                continue;
            }
            // Request accounting spans navigation generations. A stale reply must
            // still release its slot, while its page/state remains ignored.
            if let Some(tab) = self.tabs.list.iter_mut().find(|tab| tab.id == r.id) {
                if !r.resumed {
                    tab.outstanding = tab.outstanding.saturating_sub(1);
                } else {
                    tab.gallery.retell();
                }
                tab.busy = tab.outstanding > 0;
            }
            if let Some(t) = self
                .tabs
                .list
                .iter_mut()
                .find(|t| t.id == r.id && t.generation == r.generation)
            {
                // Background replies must validate a paused edit against its own page too.
                if t.id == self.tabs.focused_id || t.resume_edit.is_some() {
                    if r.navigation
                        || r.result
                            .as_ref()
                            .is_ok_and(|reply| reply.commits.iter().any(|c| !c.same_document))
                    {
                        t.editor.invalidate();
                        t.resume_edit = None;
                        t.control = None;
                    } else if let Ok(reply) = &r.result {
                        if let Some(page) = &reply.page {
                            t.editor.refresh(&t.page.forms, &page.forms);
                            if t.control.as_ref().is_some_and(|edit| {
                                !page.controls.iter().any(|field| edit.matches(field))
                            }) {
                                t.control = None;
                            }
                        }
                    }
                }
                match r.result {
                    Ok(mut reply) => {
                        for commit in &reply.commits {
                            t.commit(commit);
                        }
                        let returned_frame = reply.frame.take();
                        if let Some(token) = r.preview {
                            if token == self.preview.token && t.id == self.tabs.focused_id {
                                self.preview.loading = false;
                                if let Some(clip) = r.video {
                                    self.preview.video = Some(crate::video::Playback::new(clip));
                                    self.status = if self.preview.place.is_some() {
                                        "Playing the first 30 s, silent · Space pauses · p with sound in mpv"
                                    } else {
                                        self.mode = Mode::VideoView;
                                        "Video ready · Esc returns"
                                    }
                                    .into();
                                } else if let Some(frame) = returned_frame {
                                    self.preview.frame = Some(frame);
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
                            if t.id == self.tabs.focused_id {
                                self.status = format!("Download #{id} queued · F7 downloads");
                                self.downloads.back = if t.url.is_empty() {
                                    Mode::Address
                                } else {
                                    Mode::Browse
                                };
                                self.mode = Mode::Downloads;
                                self.downloads.selected = 0;
                            }
                            continue;
                        }
                        t.document_budget = r.document_budget;
                        if let Some(post) = r.post_document {
                            t.set_post_document(post);
                        }
                        if r.navigation {
                            t.post_auth_challenge =
                                r.challenge.as_ref().is_some_and(|c| c.post.is_some());
                        }
                        for field in r.acknowledged {
                            if t.dirty_fields.get(&field.target) == Some(&field) {
                                t.dirty_fields.remove(&field.target);
                            }
                        }
                        let mut after = r.after;
                        if r.outgrown {
                            // The reply that says so may carry no page: a refused script need
                            // not change anything.
                            let shown = reply.page.as_ref().unwrap_or(&t.page);
                            // Nothing to read, so nothing is lost by opening it again now.
                            if crate::network::diagnose::blank(shown)
                                && t.id == self.tabs.focused_id
                                && matches!(self.mode, Mode::Browse)
                                && self.intent.pending.is_none()
                                && t.dirty_fields.is_empty()
                                && !t.posted_at(t.position)
                            {
                                self.intent.pending =
                                    Some(PendingNavigation::history(t.url.clone(), t.position));
                            }
                            reply.page.as_mut().unwrap_or(&mut t.page).warnings.push(
                                "A larger budget is available the next time this site opens".into(),
                            );
                        }
                        if let Some(mut page) = reply.page {
                            let mut blocked_submit = false;
                            if let Some(After::Submit(target, submission, Some(from))) = &mut after
                            {
                                // The page's submit handler ran: read the form as it is now.
                                let form = page.forms.iter().find(|f| f.node_id == Some(from.form));
                                match form.map(|form| (form, form.button(from.button))) {
                                    None => after = None,
                                    // The chosen button is gone; another one means something else.
                                    Some((_, None)) if from.button.is_some() => {
                                        blocked_submit = true
                                    }
                                    Some((form, button)) => {
                                        submission.fields = form.params(button);
                                        submission.method = form.method_for(button).to_owned();
                                        let url =
                                            resolve_form(&t.url, &page, form.action_for(button));
                                        blocked_submit = !form.supported
                                            || url.is_err()
                                            || submission.upload_field != form.upload_field();
                                        if let Ok(url) = url {
                                            *target = url.to_string();
                                        }
                                    }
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
                            if t.id == self.tabs.focused_id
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
                                } else if let Some(why) =
                                    page.warnings.iter().find(|w| w.starts_with("Why: "))
                                {
                                    format!("{why} · F8 details")
                                } else if let Some(status) = r.document_error {
                                    format!("HTTP {status} · F8 details")
                                } else if view::player_refused(&page.lines) {
                                    "The page's own video player cannot run in Metis · p plays this page in mpv, t in this terminal"
                                        .into()
                                } else if page.warnings.is_empty() {
                                    "Loaded".into()
                                } else if self.config.limits.mode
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
                                let skipped = tab::buried_main(&page);
                                let cut = tab::styles_cut(&page);
                                t.accept(r.generation, Ok(page));
                                if skipped.is_some_and(|row| row == t.scroll as usize)
                                    && t.id == self.tabs.focused_id
                                    && load_status
                                {
                                    self.status = if cut {
                                        "Styles cut to fit: showing main content · Up for menus · E Expanded"
                                    } else {
                                        "Skipped to the main content · g for the top of the page"
                                    }
                                    .into();
                                }
                                if let Some(challenge) = r.challenge {
                                    if t.id == self.tabs.focused_id && self.mode == Mode::Browse {
                                        self.sign_in = Some(sign_in::SignIn::new(t, challenge));
                                        self.mode = Mode::SignIn;
                                        self.status.clear();
                                    }
                                }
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
                                    if t.id == self.tabs.focused_id {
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
                                    let size = terminal.size()?;
                                    let height = size.height.saturating_sub(draw::CHROME_ROWS);
                                    t.scroll = t
                                        .viewport((size.width, height))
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
                            if token == self.preview.token && t.id == self.tabs.focused_id {
                                self.preview.loading = false;
                                self.preview.frame = None;
                                self.status = format!(
                                    "{} preview failed: {error}",
                                    if r.video_preview { "Video" } else { "Image" }
                                );
                                if self.preview.place.take().is_none() {
                                    self.mode = if r.video_preview {
                                        Mode::Videos
                                    } else {
                                        self.preview.back.take().unwrap_or(Mode::Images)
                                    };
                                }
                            }
                            continue;
                        }
                        t.page.has_timers = false;
                        t.dirty_fields.clear();
                        if r.navigation && t.provisional {
                            // An error page would replace text that is being read.
                            t.keep_preview();
                            if t.id == self.tabs.focused_id {
                                self.status = format!(
                                    "The page did not finish loading · r reloads · {error}"
                                );
                            }
                            continue;
                        }
                        if r.navigation {
                            t.accept(r.generation, Err(error.clone()));
                        }
                        if t.id == self.tabs.focused_id {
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
        // A preview can be read and left, not acted on.
        let shown = &self.tabs.list[self.tabs.active];
        if shown.provisional
            && self
                .intent
                .activation
                .is_some_and(|index| !shown.plain_link(index))
        {
            self.intent.activation = None;
            self.status = if shown.loading.is_some() {
                "Page still loading"
            } else {
                "The page did not finish loading · r reloads"
            }
            .into();
        }
        if let Some((index, tab)) = self.intent.direct_link.take() {
            let t = &self.tabs.list[self.tabs.active];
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
                        .filter(|target| crate::network::http_url(target).is_ok())
                        .map(String::from);
                    match target {
                        None => self.status = "This link cannot be opened in a tab.".into(),
                        Some(target) if tab == LinkTab::Current => {
                            self.intent.pending =
                                Some(PendingNavigation::link(target, t.url.clone()));
                        }
                        Some(_) if self.tabs.list.len() == self.config.limits.max_tabs => {
                            self.status = format!(
                                "Maximum {} tabs for this profile.",
                                self.config.limits.max_tabs
                            );
                        }
                        Some(target) => {
                            let source = t.url.clone();
                            let new_tab = Tab::home(self.tabs.next_id, self.profile);
                            if activate_tab(&self.net.tx, &new_tab, None, &mut self.status) {
                                self.tabs.list.push(new_tab);
                                self.tabs.next_id += 1;
                                self.tabs.active = self.tabs.list.len() - 1;
                                self.intent.pending = Some(PendingNavigation::link(target, source));
                            }
                        }
                    }
                }
                Some(_) if tab == LinkTab::Current => {
                    self.status = "Only plain links open directly.".into()
                }
                Some(_) => self.status = "Only plain links open in a new tab.".into(),
                None => self.status = "Link number is not on this page".into(),
            }
        }
        let video = self.intent.activation.and_then(|index| {
            let links = &self.tabs.list[self.tabs.active].page.links;
            links.get(index)?.video.map(|video| (index, video))
        });
        if let Some((index, video)) = video {
            self.intent.activation = None;
            self.tabs.list[self.tabs.active].link = index;
            self.play_in_page(terminal, video)?;
        }
        if let Some(index) = self.intent.activation.take() {
            let t = &mut self.tabs.list[self.tabs.active];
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
                            &self.net.tx,
                            t,
                            edit.command(terminal.size()?.width as usize),
                            None,
                        ) {
                            self.status = "Request queue full; try again".into();
                        }
                    } else {
                        let suggests = field.suggests;
                        t.control = Some(edit);
                        self.mode = Mode::Control;
                        if suggests {
                            let width = terminal.size()?.width as usize;
                            let press = crate::protocol::Command::Event {
                                target: id,
                                kind: "click".into(),
                                value: None,
                                width,
                            };
                            send_command(&self.net.tx, t, press, None);
                        }
                    }
                } else if let Some(form) = link.form {
                    if t.page.csp {
                        self.status = "Form blocked by page security policy".into();
                    } else {
                        t.editor = crate::forms::Editor::new(form);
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
                            &self.net.tx,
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
                        self.intent.pending = Some(PendingNavigation::link(target, t.url.clone()));
                    }
                }
            } else {
                self.status = "Link number is not on this page".into();
            }
        }
        if let Some(after) = self.tabs.list[self.tabs.active].deferred.take() {
            match after {
                After::Reader(requested) => {
                    self.status = if self.tabs.list[self.tabs.active].page.reader {
                        "Reader mode · R for full page"
                    } else if requested {
                        "No visible main or single article found."
                    } else {
                        "Full page · R for reader mode"
                    }
                    .into();
                }
                After::Download(url, source, hint) => {
                    let page = &self.tabs.list[self.tabs.active].page;
                    if !crate::csp::Policy::new(
                        &self.tabs.list[self.tabs.active].url,
                        &page.policies,
                    )
                    .download()
                    {
                        self.status = "Downloads blocked by page sandbox policy".into();
                        return Ok(Flow::Next);
                    }
                    match self
                        .downloads
                        .handle
                        .named(&url, Some(&source), Some(&hint))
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
                After::Navigate(url, source) => {
                    self.intent.pending = Some(PendingNavigation::link(url, source));
                }
                After::Submit(url, submission, _) if submission.upload_field.is_some() => {
                    self.start_upload(url, submission);
                }
                After::Submit(url, submission, _) => {
                    self.intent.pending = Some(PendingNavigation::submit(url, submission));
                }
            }
        }
        let shown = &mut self.tabs.list[self.tabs.active];
        if std::mem::take(&mut shown.asleep) && self.intent.pending.is_none() {
            self.intent.pending = Some(PendingNavigation::history(
                shown.url.clone(),
                shown.position,
            ));
        }
        let pictures = self.shows_pictures();
        if let Some(pending) = self.intent.pending.take() {
            match pending.destination(&self.config.settings) {
                Ok(url) => {
                    let t = &mut self.tabs.list[self.tabs.active];
                    if let Some(index) = pending.history_index.filter(|&index| {
                        t.posted_at(index)
                            && pending.submission.is_none()
                            && !(index == t.position && t.post_auth_challenge)
                    }) {
                        if index != t.position || t.url.is_empty() {
                            t.show_post_result_unavailable(index);
                        }
                        self.mode = Mode::Browse;
                        self.status =
                            "Form result cannot be reloaded · Ctrl+L opens an address".into();
                        return Ok(Flow::Next);
                    }
                    let posted = pending
                        .submission
                        .as_ref()
                        .is_some_and(|form| form.method == "POST");
                    let initiator = pending
                        .submission
                        .as_ref()
                        .map(|s| s.source.clone())
                        .or(pending.initiator);
                    let progress = loader::Progress::new();
                    let traversal =
                        pending
                            .history_index
                            .and_then(|index| match index.cmp(&t.position) {
                                std::cmp::Ordering::Less if index + 1 == t.position => Some(-1),
                                std::cmp::Ordering::Greater if index == t.position + 1 => Some(1),
                                _ => None,
                            });
                    match self.net.tx.try_send(Request {
                        task: Task::Load(progress.clone(), traversal),
                        after: None,
                        id: t.id,
                        generation: t.generation + 1,
                        url: url.clone(),
                        width: terminal.size()?.width as usize,
                        height: terminal
                            .size()?
                            .height
                            .saturating_sub(draw::CHROME_ROWS + 1)
                            as usize,
                        javascript: self.config.settings.javascript,
                        reader: t.wants_reader(&url, pending.history_index),
                        pictures,
                        initiator,
                        submission: pending.submission,
                    }) {
                        Ok(()) => {
                            t.dirty_fields.clear();
                            t.navigate(url, pending.history_index, progress);
                            t.set_post_document(posted);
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
        if !self.tabs.list[self.tabs.active].busy
            && self.tabs.list[self.tabs.active].loading.is_none()
            && !self.tabs.list[self.tabs.active].dirty_fields.is_empty()
        {
            let fields = self.tabs.list[self.tabs.active]
                .dirty_fields
                .values()
                .cloned()
                .collect();
            let width = terminal.size()?.width as usize;
            send_command(
                &self.net.tx,
                &mut self.tabs.list[self.tabs.active],
                crate::protocol::Command::Fields {
                    fields,
                    submit: None,
                    submitter: None,
                    width,
                },
                None,
            );
        }
        if let Some(width) = self.tabs.list[self.tabs.active].reflow {
            if !self.tabs.list[self.tabs.active].busy
                && self.tabs.list[self.tabs.active].loading.is_none()
            {
                self.tabs.list[self.tabs.active].reflow = None;
                if self.tabs.list[self.tabs.active].video.is_some() || self.mode == Mode::VideoView
                {
                    // The native raster scales validated samples to the new viewport.
                } else if self.tabs.list[self.tabs.active].image.is_some()
                    || self.mode == Mode::ImageView
                {
                    let token = (self.mode == Mode::ImageView).then_some(self.preview.token);
                    let rows = terminal
                        .size()?
                        .height
                        .saturating_sub(draw::CHROME_ROWS + 1)
                        as usize;
                    request_media(
                        &self.net.tx,
                        &mut self.tabs.list[self.tabs.active],
                        Task::ResizeImage { preview: token },
                        String::new(),
                        width,
                        rows,
                    );
                } else {
                    send_command(
                        &self.net.tx,
                        &mut self.tabs.list[self.tabs.active],
                        crate::protocol::Command::Resize {
                            width,
                            rows: Some(
                                terminal.size()?.height.saturating_sub(draw::CHROME_ROWS) as usize
                            ),
                        },
                        None,
                    );
                }
            }
        }
        let tab = &mut self.tabs.list[self.tabs.active];
        let row = usize::from(tab.popup.unwrap_or(tab.scroll));
        let moved = tab.page.follows_scroll && tab.told_row != Some(row);
        if self.last_tick.elapsed() >= Duration::from_millis(100) && (tab.page.has_timers || moved)
        {
            let width = terminal.size()?.width as usize;
            let row = tab.page.follows_scroll.then_some(row);
            let tick = crate::protocol::Command::Tick { width, row };
            if send_command(&self.net.tx, tab, tick, None) {
                tab.told_row = row.or(tab.told_row);
            }
            self.last_tick = std::time::Instant::now();
        }
        Ok(Flow::Proceed)
    }

    pub(super) fn update_suggestions(&mut self) -> Result<Flow> {
        let context = (
            self.config.settings.suggestion_url.clone(),
            self.config.online_suggestions(),
            self.mode == Mode::Address,
        );
        if self.mode != Mode::Address {
            self.field.selected = false;
            self.field.caret = 0;
        }
        // A prefilled address was not typed, so it is not looked up and is never sent anywhere.
        let typed = if self.field.selected {
            ""
        } else {
            self.field.text.as_str()
        };
        if typed != self.suggest.query || context != self.suggest.context {
            self.suggest.query = typed.to_string();
            self.suggest.context = context;
            self.suggest.generation = self.suggest.remote.invalidate();
            self.suggest.due = (self.mode == Mode::Address
                && self.config.online_suggestions()
                && crate::suggestions::query(typed).is_some())
            .then(|| std::time::Instant::now() + Duration::from_millis(250));
            self.suggest.items = address_suggestions(self.db, typed)?;
            self.suggest.selected = None;
        }
        if self
            .suggest
            .due
            .is_some_and(|due| std::time::Instant::now() >= due)
        {
            if let Some(query) = crate::suggestions::query(typed) {
                if self.suggest.remote.request(crate::suggestions::Job {
                    generation: self.suggest.generation,
                    endpoint: self.config.settings.suggestion_url.clone(),
                    query,
                }) {
                    self.suggest.due = None;
                }
            }
        }
        while let Some(reply) = self.suggest.remote.poll() {
            if reply.generation == self.suggest.generation
                && self.mode == Mode::Address
                && self.config.online_suggestions()
            {
                for phrase in &reply.phrases {
                    if self.suggest.items.len() >= 12 {
                        break;
                    }
                    if !self
                        .suggest
                        .items
                        .iter()
                        .any(|(_, target)| target == phrase)
                    {
                        self.suggest
                            .items
                            .push((format!("Search suggestion · {phrase}"), phrase.clone()));
                    }
                }
            }
        }
        Ok(Flow::Proceed)
    }
}
