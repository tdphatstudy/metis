use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    /// The handler did not consume the event; the next stage looks at it.
    Proceed,
    /// Handled: go back to the top of the loop.
    Next,
    /// Leave the browser.
    Quit,
}

pub(super) struct Ctx<'v> {
    pub(super) key: crossterm::event::KeyEvent,
    pub(super) ctrl: bool,
    pub(super) alt: bool,
    pub(super) viewport: &'v Viewport,
}

/// Whatever changes when the page moves on the screen: tab, scrolling, window, mode and size.
pub(super) type InView = ((u64, u64), (u16, u16), bool, Mode, Option<(u16, u16)>);

/// The media opened from a page's image or video list.
#[derive(Default)]
pub(super) struct Preview {
    pub(super) video: Option<crate::video::Playback>,
    pub(super) video_url: String,
    /// Replies to an abandoned preview carry an older token.
    pub(super) token: u64,
    pub(super) frame: Option<metis_engine::media::Frame>,
    pub(super) loading: bool,
    /// It plays inside a page instead of in a view of its own.
    pub(super) place: Option<pictures::Place>,
    /// Where Esc leads from a picture.
    pub(super) back: Option<Mode>,
}

/// What is offered under the address being typed.
pub(super) struct Suggest {
    pub(super) remote: crate::suggestions::Suggestions,
    pub(super) generation: u64,
    /// When the typed text is sent to the provider.
    pub(super) due: Option<std::time::Instant>,
    pub(super) context: (String, bool, bool),
    pub(super) query: String,
    pub(super) items: Vec<(String, String)>,
    pub(super) selected: Option<usize>,
}
impl Suggest {
    fn new() -> Self {
        Self {
            remote: crate::suggestions::Suggestions::new(),
            generation: 0,
            due: None,
            context: Default::default(),
            query: String::new(),
            items: Vec::new(),
            selected: None,
        }
    }
}

/// The open tabs and the ones recently closed.
pub(super) struct TabSet {
    pub(super) list: Vec<Tab>,
    pub(super) active: usize,
    pub(super) next_id: u64,
    /// The tab replies are applied to as the foreground one.
    pub(super) focused_id: u64,
    /// Addresses of closed tabs, the latest last.
    pub(super) closed: Vec<(String, bool)>,
}

/// The one line being typed: an address, a search, a setting, a command.
#[derive(Default)]
pub(super) struct TextField {
    pub(super) text: String,
    /// Bytes of the address after the caret, so that typing leaves it where it is.
    pub(super) caret: usize,
    /// The box holds the page's own address, all selected: the next character replaces it,
    /// Backspace clears it, Right or End keeps it for editing.
    pub(super) selected: bool,
}

pub(super) struct Downloads {
    pub(super) handle: crate::downloads::Handle,
    pub(super) selected: usize,
    /// The mode the downloads view returns to.
    pub(super) back: Mode,
    /// The last key asked to quit while downloads were running; the same request again quits.
    pub(super) confirm_quit: bool,
    pub(super) quit_armed: bool,
    _manager: crate::downloads::Manager,
}

/// The profile's settings and what this session made of them.
pub(super) struct Config {
    pub(super) path: std::path::PathBuf,
    pub(super) settings: crate::config::Settings,
    pub(super) limits: crate::limits::Limits,
    pub(super) options: Options,
    pub(super) capacity_label: &'static str,
    /// The selected row of the settings view.
    pub(super) row: usize,
    /// The row that asked whether to delete something.
    pub(super) confirm: Option<settings::Row>,
}

/// Selection and scroll state of the views that cover the page.
pub(super) struct Panels {
    pub(super) diagnostic_scroll: u16,
    pub(super) help_scroll: u16,
    pub(super) history: HistoryView,
    pub(super) history_back: Mode,
    pub(super) image_selected: usize,
    pub(super) video_selected: usize,
    pub(super) palette_selected: usize,
}

/// What a key or a reply asked for, carried out before the next frame.
#[derive(Default)]
pub(super) struct Intent {
    pub(super) pending: Option<PendingNavigation>,
    pub(super) activation: Option<usize>,
    pub(super) direct_link: Option<(usize, LinkTab)>,
    /// The page to restart in Expanded mode with.
    pub(super) reopen: Option<String>,
}

/// The way to the broker thread and what it shares with the TUI.
pub(super) struct Net {
    pub(super) tx: std::sync::Arc<std::sync::mpsc::SyncSender<super::Request>>,
    pub(super) responses: mpsc::Receiver<super::Response>,
    pub(super) cookies: std::sync::Arc<crate::cookies::Jar>,
    pub(super) logins: std::sync::Arc<crate::network::auth::Credentials>,
    /// Counts replies applied to any tab.
    pub(super) page_changes: u64,
}

pub(super) struct App<'a> {
    pub(super) tabs: TabSet,
    pub(super) mode: Mode,
    pub(super) field: TextField,
    pub(super) status: String,
    pub(super) intent: Intent,
    pub(super) upload: Option<upload::Prompt>,
    pub(super) sign_in: Option<sign_in::SignIn>,
    pub(super) downloads: Downloads,
    pub(super) config: Config,
    pub(super) panels: Panels,
    pub(super) preview: Preview,
    pub(super) suggest: Suggest,
    pub(super) player: crate::player::Player,
    pub(super) net: Net,
    pub(super) session: session::Session,
    pub(super) depth: crate::terminal::Depth,
    pub(super) last_tick: std::time::Instant,
    pub(super) animation_clock: std::time::Instant,
    pub(super) last_size: Option<(u16, u16)>,
    /// When a typed character was last dropped because the page was loading.
    /// What was in view, and since when.
    pub(super) still: (InView, std::time::Instant),
    pub(super) dropped_typing: Option<super::browse::Dropped>,
    pub(super) db: &'a Connection,
    pub(super) profile: &'a str,
}

impl Config {
    pub(super) fn data_saver(&self) -> bool {
        self.options.data_saver || self.settings.data_saver
    }

    pub(super) fn online_suggestions(&self) -> bool {
        self.settings.search_suggestions && !self.data_saver()
    }
}

impl<'a> App<'a> {
    pub(super) fn new(
        db: &'a Connection,
        place: &'a crate::profiles::Place,
        initial: Option<String>,
        options: Options,
    ) -> Result<Self> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS page_metadata(url TEXT PRIMARY KEY,title TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS bookmark_names(url TEXT PRIMARY KEY,name TEXT NOT NULL)",
        )?;
        let profile = place.name.as_str();
        let config_path = place.config.clone();
        let settings = crate::config::load(&config_path)?;
        crate::terminal::set_mouse(settings.mouse);
        crate::i18n::set(settings.language);
        crate::admin::set_expanded_sites(&settings.expanded_sites);
        if options.resource_mode == Some(crate::limits::ResourceMode::Standard) {
            crate::admin::lock_standard();
        }
        crate::admin::set_auto_expand(
            settings.auto_expand && !options.data_saver && !settings.data_saver,
        );
        let mut limits = options
            .resource_mode
            .map(crate::limits::Limits::for_mode)
            .unwrap_or_else(|| settings.limits.clone());
        limits.max_tabs = settings.limits.max_tabs;
        limits.validate()?;
        let capacity_label = if limits.mode == crate::limits::ResourceMode::Expanded {
            "Expanded | "
        } else {
            ""
        };
        let broker = crate::network::Broker::new(&place.data, limits.clone())?;
        let cookies = broker.cookies();
        let logins = broker.logins();
        let manager = crate::downloads::Manager::new(
            &place.data,
            place.downloads.clone(),
            cookies.clone(),
            logins.clone(),
        )?;
        let handle = manager.handle.clone();
        let (tx, responses) = loader::start(broker, limits.clone(), handle.clone())?;
        let session = session::Session::open(db)?;
        let status = session.offer();
        let pending = initial
            .or_else(|| (!settings.homepage.is_empty()).then(|| settings.homepage.clone()))
            .map(PendingNavigation::address);
        let mut first = Tab::home(1, profile);
        first.set_page(home_page(db, profile));
        Ok(Self {
            tabs: TabSet {
                list: vec![first],
                active: 0,
                next_id: 2,
                focused_id: 0,
                closed: Vec::new(),
            },
            mode: Mode::Address,
            field: TextField::default(),
            status,
            intent: Intent {
                pending,
                ..Intent::default()
            },
            sign_in: None,
            upload: None,
            downloads: Downloads {
                handle,
                selected: 0,
                back: Mode::Browse,
                confirm_quit: false,
                quit_armed: false,
                _manager: manager,
            },
            config: Config {
                path: config_path,
                settings,
                options,
                limits,
                capacity_label,
                row: 0,
                confirm: None,
            },
            panels: Panels {
                diagnostic_scroll: 0,
                help_scroll: 0,
                history: HistoryView::default(),
                history_back: Mode::Browse,
                image_selected: 0,
                video_selected: 0,
                palette_selected: 0,
            },
            preview: Preview::default(),
            suggest: Suggest::new(),
            player: Default::default(),
            net: Net {
                tx,
                responses,
                cookies,
                logins,
                page_changes: 0,
            },
            session,
            depth: crate::terminal::Depth::detect(),
            last_tick: std::time::Instant::now(),
            animation_clock: std::time::Instant::now(),
            last_size: crossterm::terminal::size().ok(),
            dropped_typing: None,
            still: (
                ((0, 0), (0, 0), false, Mode::Address, None),
                std::time::Instant::now(),
            ),
            db,
            profile,
        })
    }

    pub(super) fn run_loop<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> Result<Exit> {
        macro_rules! phase {
            ($call:expr) => {
                match $call? {
                    Flow::Proceed => {}
                    Flow::Next => continue,
                    Flow::Quit => break,
                }
            };
        }
        // An idle browser must cost no CPU: a frame is drawn only when something may differ.
        let mut frame = None;
        loop {
            if let Some(signal) = crate::signals::received() {
                self.save_session();
                return Ok(Exit::Signal(signal));
            }
            phase!(self.housekeeping());
            phase!(self.drain_responses(terminal));
            phase!(self.advance(terminal));
            phase!(self.update_suggestions());
            self.load_pictures(terminal)?;
            self.note_movement();
            let shown = self.fingerprint();
            if frame.as_ref().is_none_or(|(_, old)| *old != shown) {
                frame = Some((self.draw(terminal)?, shown));
            }
            let Some(event) = self.next_event()? else {
                continue;
            };
            let Some(((page_area, viewport), _)) = frame.take() else {
                continue;
            };
            phase!(self.handle_event(terminal, event, page_area, &viewport));
        }
        Ok(match self.intent.reopen.take() {
            Some(url) => {
                // The new process opens this page itself.
                // At worst it also offers it with F9.
                let _ = self.session.forget(self.db);
                Exit::Expanded(url)
            }
            None => Exit::Quit,
        })
    }

    /// What can change the screen without a key, mouse or resize event (which always redraw).
    fn fingerprint(&self) -> impl PartialEq {
        let t = &self.tabs.list[self.tabs.active];
        let downloads = self.downloads.handle.snapshot();
        // Spinners and playing video need a new frame on every tick.
        let animating = self.preview.loading
            || self.tabs.list.iter().any(|tab| tab.loading.is_some())
            || t.video.is_some()
            || self.preview.video.is_some()
            || downloads.iter().any(|job| job.active());
        (
            animating.then(|| self.animation_clock.elapsed().as_millis() / 50),
            t.video
                .as_ref()
                .or(self.preview.video.as_ref())
                .map(|video| video.index()),
            (self.net.page_changes, self.at_rest(), t.popup),
            (self.mode, self.tabs.active, t.id, t.generation),
            self.status.clone(),
            self.downloads.confirm_quit,
            (
                self.suggest.items.clone(),
                // A finished or failed download must replace its last progress frame.
                downloads
                    .into_iter()
                    .map(|job| (job.id, job.state))
                    .collect::<Vec<_>>(),
            ),
        )
    }

    /// Quit, or ask first when that would throw away unfinished downloads.
    pub(super) fn request_quit(&mut self) -> Flow {
        if self.downloads.quit_armed
            || !self
                .downloads
                .handle
                .snapshot()
                .iter()
                .any(|job| job.active())
        {
            return Flow::Quit;
        }
        self.downloads.confirm_quit = true;
        Flow::Next
    }

    /// The next terminal event, or `None` after a quiet tick with nothing to do.
    fn next_event(&mut self) -> Result<Option<Event>> {
        // A resize is normally an `Event::Resize`, but a sandbox or multiplexer may not forward
        // SIGWINCH; an idle tick therefore also compares the terminal size with the last one seen.
        Ok(Some(if event::poll(self.patience())? {
            event::read()?
        } else {
            match crossterm::terminal::size() {
                Ok(now) if self.last_size.is_some_and(|last| last != now) => {
                    Event::Resize(now.0, now.1)
                }
                _ => return Ok(None),
            }
        }))
    }

    /// How long to wait for input. Replies, timers and animations are looked at between
    /// waits, so only a browser with none of those pending may sleep longer.
    fn patience(&self) -> Duration {
        let suggesting = self.mode == Mode::Address && self.config.online_suggestions();
        let busy = suggesting
            || self.intent.pending.is_some()
            || self.intent.activation.is_some()
            || self.intent.direct_link.is_some()
            || self.suggest.due.is_some()
            || self.preview.loading
            || self.preview.video.is_some()
            || self.tabs.list[self.tabs.active].gallery.waiting()
            || !self.at_rest()
            || self.tabs.list[self.tabs.active].page.has_timers
            || self
                .tabs
                .list
                .iter()
                .any(|tab| tab.busy || tab.loading.is_some() || tab.video.is_some())
            || self
                .tabs
                .list
                .iter()
                .any(|tab| tab.reflow.is_some() || tab.deferred.is_some())
            || self
                .downloads
                .handle
                .snapshot()
                .iter()
                .any(|job| job.active());
        // Shorter than the time between two pictures of a video, to show each on time.
        let playing = |video: &Option<crate::video::Playback>| {
            video.as_ref().is_some_and(|video| video.playing())
        };
        let video =
            playing(&self.preview.video) || playing(&self.tabs.list[self.tabs.active].video);
        Duration::from_millis(match (video, busy) {
            (true, _) => 15,
            (_, true) => 30,
            _ => 250,
        })
    }

    fn handle_event<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        event: Event,
        page_area: ratatui::layout::Rect,
        viewport: &Viewport,
    ) -> Result<Flow> {
        let previous = self.tabs.list[self.tabs.active].id;
        let editing = matches!(self.mode, Mode::Control | Mode::Form).then_some(self.mode);
        // Someone who does anything with a preview keeps their place when it is replaced.
        if matches!(event, Event::Key(_) | Event::Mouse(_)) {
            let tab = &mut self.tabs.list[self.tabs.active];
            tab.preview_read |= tab.provisional;
            let acts = match &event {
                Event::Key(key) => key.kind != KeyEventKind::Release,
                Event::Mouse(pointer) => !matches!(pointer.kind, event::MouseEventKind::Moved),
                _ => false,
            };
            if acts {
                tab.route = None;
            }
        }
        let result = match event {
            Event::Resize(width, height) => self.on_resize(width, height),
            Event::Paste(text) => self.on_paste(&text),
            Event::Mouse(pointer) => self.on_mouse(terminal, pointer, page_area, viewport),
            Event::Key(key) => self.on_key(terminal, key, viewport),
            _ => Ok(Flow::Next),
        };
        if previous != self.tabs.list[self.tabs.active].id {
            // An unfinished edit belongs to its original tab, including when the user
            // switches by mouse or closes a different tab. Never persist draft text.
            if let Some(tab) = self.tabs.list.iter_mut().find(|tab| tab.id == previous) {
                tab.resume_edit = editing;
            }
            if self.mode == Mode::Browse {
                if let Some(mode) = self.tabs.list[self.tabs.active].resume_edit.take() {
                    self.mode = mode;
                }
            }
        }
        result
    }

    fn on_key<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        key: crossterm::event::KeyEvent,
        viewport: &Viewport,
    ) -> Result<Flow> {
        if key.kind == KeyEventKind::Release {
            return Ok(Flow::Next);
        }
        let mut key = key;
        // The profile's own keys, where letters are commands rather than text.
        if let KeyCode::Char(c) = key.code {
            if self.mode == Mode::Browse
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                if let Some(to) = self.config.settings.remapped(c) {
                    key.code = KeyCode::Char(to);
                }
            }
        }
        self.dispatch_key(terminal, key, viewport)
    }

    pub(super) fn dispatch_key<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        key: crossterm::event::KeyEvent,
        viewport: &Viewport,
    ) -> Result<Flow> {
        self.downloads.quit_armed = std::mem::take(&mut self.downloads.confirm_quit);
        let k = Ctx {
            key,
            ctrl: key.modifiers.contains(KeyModifiers::CONTROL),
            alt: key.modifiers.contains(KeyModifiers::ALT),
            viewport,
        };
        // Each stage either handles the key (`Next`/`Quit`) or passes it on, in this order.
        macro_rules! stage {
            ($call:expr) => {
                match $call? {
                    Flow::Proceed => {}
                    other => return Ok(other),
                }
            };
        }
        stage!(self.global_keys(terminal, &k));
        stage!(self.palette_keys(terminal, &k));
        stage!(self.image_view_keys(terminal, &k));
        stage!(self.images_keys(terminal, &k));
        stage!(self.videos_keys(terminal, &k));
        stage!(self.video_view_keys(terminal, &k));
        stage!(self.downloads_keys(&k));
        stage!(self.history_keys(terminal, &k));
        stage!(self.control_keys(terminal, &k));
        stage!(self.upload_keys(&k));
        stage!(self.sign_in_keys(&k));
        stage!(self.form_keys(terminal, &k));
        stage!(self.settings_keys(&k));
        stage!(self.text_mode_keys(&k));
        stage!(self.browse_keys(terminal, &k));
        Ok(Flow::Next)
    }

    /// Where `p` / `t` should play, and how the picture is drawn there.
    pub(super) fn video_context(
        &self,
        code: KeyCode,
    ) -> (bool, crate::terminal::Depth, crate::player::Place) {
        // `t` always plays here; the other keys prefer a window when there is a desktop.
        let ascii = self.config.settings.ascii_borders || crate::chrome::ascii();
        let page_depth = if self.config.settings.theme == crate::config::Theme::Monochrome {
            crate::terminal::Depth::Mono
        } else {
            self.depth
        };
        let place = if code == KeyCode::Char('t') {
            crate::player::Place::Terminal {
                depth: page_depth,
                ascii,
            }
        } else {
            crate::player::Place::choose(page_depth, ascii)
        };
        (ascii, page_depth, place)
    }
}
