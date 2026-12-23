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

pub(super) struct App<'a> {
    pub(super) capacity_label: &'static str,
    pub(super) active_id: u64,
    pub(super) reopen: Option<String>,
    /// The last key asked to quit while downloads were running; the same request again quits.
    pub(super) confirm_quit: bool,
    pub(super) quit_armed: bool,
    pub(super) session: session::Session,
    pub(super) depth: crate::terminal::Depth,
    pub(super) config_path: std::path::PathBuf,
    pub(super) settings: crate::config::Settings,
    pub(super) effective_limits: crate::limits::Limits,
    pub(super) setting_index: usize,
    pub(super) cookies: std::sync::Arc<crate::cookies::Jar>,
    pub(super) confirm_clear_cookies: bool,
    pub(super) downloads: crate::downloads::Handle,
    pub(super) tx: std::sync::Arc<std::sync::mpsc::SyncSender<super::Request>>,
    pub(super) responses: mpsc::Receiver<super::Response>,
    pub(super) tabs: Vec<Tab>,
    pub(super) active: usize,
    pub(super) next_id: u64,
    pub(super) mode: Mode,
    pub(super) input: String,
    pub(super) address_selected: bool,
    pub(super) caret: usize,
    pub(super) status: String,
    pub(super) pending: Option<PendingNavigation>,
    pub(super) control: Option<control::Control>,
    pub(super) editor: crate::forms::Editor,
    pub(super) activation: Option<usize>,
    pub(super) open_new: Option<usize>,
    pub(super) last_tick: std::time::Instant,
    pub(super) download_selected: usize,
    pub(super) downloads_return: Mode,
    pub(super) image_selected: usize,
    pub(super) video_selected: usize,
    pub(super) player: crate::player::Player,
    pub(super) preview_video: Option<crate::video::Playback>,
    pub(super) preview_video_url: String,
    pub(super) preview_token: u64,
    pub(super) preview_frame: Option<metis_engine::media::Frame>,
    pub(super) preview_loading: bool,
    pub(super) diagnostic_scroll: u16,
    pub(super) help_scroll: u16,
    pub(super) history: HistoryView,
    pub(super) history_return: Mode,
    pub(super) remote_suggestions: crate::suggestions::Suggestions,
    pub(super) remote_generation: u64,
    pub(super) remote_due: Option<std::time::Instant>,
    pub(super) remote_context: (String, bool, bool),
    pub(super) suggestion_query: String,
    pub(super) suggestions: Vec<(String, String)>,
    pub(super) suggestion_selected: Option<usize>,
    pub(super) animation_clock: std::time::Instant,
    pub(super) last_size: Option<(u16, u16)>,
    pub(super) db: &'a Connection,
    pub(super) profile: &'a str,
    pub(super) _download_manager: crate::downloads::Manager,
}

impl<'a> App<'a> {
    pub(super) fn new(
        db: &'a Connection,
        profile: &'a str,
        initial: Option<String>,
        resource_mode: Option<crate::limits::ResourceMode>,
    ) -> Result<Self> {
        let reopen = None::<String>;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS page_metadata(url TEXT PRIMARY KEY,title TEXT NOT NULL)",
        )?;
        let depth = crate::terminal::Depth::detect();
        let config_path = crate::config::path(profile)?;
        let settings = crate::config::load(&config_path)?;
        crate::terminal::set_mouse(settings.mouse);
        let mut effective_limits = resource_mode
            .map(crate::limits::Limits::for_mode)
            .unwrap_or_else(|| settings.limits.clone());
        effective_limits.max_tabs = settings.limits.max_tabs;
        effective_limits.validate()?;
        let capacity_label = if effective_limits.mode == crate::limits::ResourceMode::Expanded {
            "Expanded | "
        } else {
            ""
        };
        let setting_index = 0usize;
        let broker =
            crate::network::Broker::new(&crate::root()?.join(profile), effective_limits.clone())?;
        let cookies = broker.cookies();
        let confirm_clear_cookies = false;
        let download_manager =
            crate::downloads::Manager::new(&crate::root()?.join(profile), cookies.clone())?;
        let downloads = download_manager.handle.clone();
        let (tx, responses) = loader::start(broker, downloads.clone())?;
        let tabs = vec![Tab::home(1, profile)];
        let active = 0usize;
        let next_id = 2;
        let mode = Mode::Address;
        let input = String::new();
        // The address box was filled with the page's own address and is all selected: the next
        // character replaces it, Backspace clears it, Right or End keeps it for editing.
        let address_selected = false;
        // Bytes of the address after the caret, so that typing leaves it where it is.
        let caret = 0usize;
        let session = session::Session::open(db)?;
        let status = session.offer();
        let pending = initial
            .or_else(|| (!settings.homepage.is_empty()).then(|| settings.homepage.clone()))
            .map(PendingNavigation::address);
        let editor = crate::forms::Editor::default();
        let activation: Option<usize> = None;
        // A link the reader asked to open in a tab of its own, without running the page's click handlers.
        let open_new: Option<usize> = None;
        let last_tick = std::time::Instant::now();
        let download_selected = 0usize;
        let downloads_return = Mode::Browse;
        let image_selected = 0usize;
        let video_selected = 0usize;
        let player = crate::player::Player::default();
        let preview_video = None::<crate::video::Playback>;
        let preview_video_url = String::new();
        let preview_token = 0u64;
        let preview_frame = None::<metis_engine::media::Frame>;
        let preview_loading = false;
        let diagnostic_scroll = 0u16;
        let help_scroll = 0u16;
        let history = HistoryView::default();
        let history_return = Mode::Browse;
        let remote_suggestions = crate::suggestions::Suggestions::new();
        let remote_generation = 0;
        let remote_due = None::<std::time::Instant>;
        let remote_context = (String::new(), false, false);
        let suggestion_query = String::new();
        let suggestions = Vec::<(String, String)>::new();
        let suggestion_selected = None::<usize>;
        let animation_clock = std::time::Instant::now();
        let last_size = crossterm::terminal::size().ok();
        Ok(Self {
            capacity_label,
            active_id: 0,
            reopen,
            confirm_quit: false,
            quit_armed: false,
            session,
            depth,
            config_path,
            settings,
            effective_limits,
            setting_index,
            cookies,
            confirm_clear_cookies,
            downloads,
            tx,
            responses,
            tabs,
            active,
            next_id,
            mode,
            input,
            address_selected,
            caret,
            status,
            pending,
            editor,
            control: None,
            activation,
            open_new,
            last_tick,
            download_selected,
            downloads_return,
            image_selected,
            video_selected,
            player,
            preview_video,
            preview_video_url,
            preview_token,
            preview_frame,
            preview_loading,
            diagnostic_scroll,
            help_scroll,
            history,
            history_return,
            remote_suggestions,
            remote_generation,
            remote_due,
            remote_context,
            suggestion_query,
            suggestions,
            suggestion_selected,
            animation_clock,
            last_size,
            db,
            profile,
            _download_manager: download_manager,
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
        loop {
            if let Some(signal) = crate::signals::received() {
                self.save_session();
                return Ok(Exit::Signal(signal));
            }
            phase!(self.housekeeping());
            phase!(self.drain_responses(terminal));
            phase!(self.advance(terminal));
            phase!(self.update_suggestions());
            let (page_area, viewport) = self.draw(terminal)?;
            let Some(event) = self.next_event()? else {
                continue;
            };
            phase!(self.handle_event(terminal, event, page_area, &viewport));
        }
        Ok(match self.reopen.take() {
            Some(url) => {
                // The new process opens this page itself.
                // At worst it also offers it with F9.
                let _ = self.session.forget(self.db);
                Exit::Expanded(url)
            }
            None => Exit::Quit,
        })
    }

    /// Quit, or ask first when that would throw away unfinished downloads.
    pub(super) fn request_quit(&mut self) -> Flow {
        if self.quit_armed || !self.downloads.snapshot().iter().any(|job| job.active()) {
            return Flow::Quit;
        }
        self.confirm_quit = true;
        Flow::Next
    }

    /// The next terminal event, or `None` after a quiet tick with nothing to do.
    fn next_event(&mut self) -> Result<Option<Event>> {
        // A resize is normally an `Event::Resize`, but a sandbox or multiplexer may not forward
        // SIGWINCH; an idle tick therefore also compares the terminal size with the last one seen.
        Ok(Some(if event::poll(Duration::from_millis(50))? {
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

    fn handle_event<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        event: Event,
        page_area: ratatui::layout::Rect,
        viewport: &Viewport,
    ) -> Result<Flow> {
        match event {
            Event::Resize(width, height) => self.on_resize(width, height),
            Event::Paste(text) => self.on_paste(&text),
            Event::Mouse(pointer) => self.on_mouse(terminal, pointer, page_area, viewport),
            Event::Key(key) => self.on_key(terminal, key, viewport),
            _ => Ok(Flow::Next),
        }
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
        self.quit_armed = std::mem::take(&mut self.confirm_quit);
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
        stage!(self.image_view_keys(terminal, &k));
        stage!(self.images_keys(terminal, &k));
        stage!(self.videos_keys(terminal, &k));
        stage!(self.video_view_keys(terminal, &k));
        stage!(self.downloads_keys(&k));
        stage!(self.history_keys(terminal, &k));
        stage!(self.control_keys(terminal, &k));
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
        let ascii = self.settings.ascii_borders || crate::chrome::ascii();
        let page_depth = if self.settings.theme == crate::config::Theme::Monochrome {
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
