mod loader;
mod view;
use crate::{
    clean,
    engine::{Link, Page},
};
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::{
    backend::Backend,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Widget},
    Terminal,
};
use rusqlite::{params, Connection};
use std::{sync::mpsc, time::Duration};

// Browser-owned notices must not inherit a website's foreground/background.
struct NativeNotice<'a> {
    text: &'a str,
    base: Style,
    scroll: u16,
}
impl Widget for NativeNotice<'_> {
    fn render(self, area: ratatui::layout::Rect, buffer: &mut ratatui::buffer::Buffer) {
        Clear.render(area, buffer);
        let style = Style::default()
            .fg(Color::Reset)
            .bg(Color::Reset)
            .patch(self.base);
        Paragraph::new(self.text)
            .style(style)
            .wrap(ratatui::widgets::Wrap { trim: false })
            .scroll((self.scroll, 0))
            .render(area, buffer);
    }
}
fn empty_page_notice(page: &Page) -> String {
    let cause = page
        .warnings
        .iter()
        .find(|warning| {
            warning.contains("exceeds byte limit")
                || warning.contains("Resource budget")
                || warning.contains("deadline")
                || warning.contains("JavaScript failed")
        })
        .or_else(|| page.warnings.first());
    let reason = cause
        .map(|warning| format!("\n{warning}"))
        .unwrap_or_default();
    let capacity_hint = if cause.is_some_and(|warning| {
        warning.contains("exceeds byte limit") && warning.contains("mode: standard")
    }) {
        "\nFor a larger resource budget, press E to reopen this page in Expanded mode (or start with: metis --resource-mode expanded)"
    } else {
        ""
    };
    format!("No visible page content.{reason}{capacity_hint}\nThis page may require web APIs that Metis does not support yet.\nF8 shows page/script diagnostics · r reloads · Ctrl+L opens another address.")
}

#[derive(Default)]
struct Tab {
    id: u64,
    generation: u64,
    url: String,
    page: Page,
    image: Option<metis_engine::media::Frame>,
    video: Option<crate::video::Playback>,
    scroll: u16,
    horizontal: u16,
    link: usize,
    history: Vec<String>,
    position: usize,
    loading: bool,
    busy: bool,
    outstanding: usize,
    reflow: Option<usize>,
    dirty_fields: std::collections::BTreeMap<usize, crate::protocol::FieldUpdate>,
    deferred: Option<After>,
    before_navigation: Option<Navigation>,
    /// Where each page of this tab was scrolled to when it was left, by address.
    left_at: std::collections::HashMap<String, u16>,
    /// The row to return to when the page being loaded finishes (back, forward and reload).
    restore: Option<u16>,
}
struct Navigation {
    url: String,
    history: Vec<String>,
    position: usize,
}
impl Tab {
    fn home(id: u64, profile: &str) -> Self {
        Self {
            id,
            page: crate::chrome::home(profile),
            ..Self::default()
        }
    }
    fn navigate(&mut self, url: String, record: bool) {
        self.before_navigation = Some(Navigation {
            url: self.url.clone(),
            history: self.history.clone(),
            position: self.position,
        });
        if record {
            if !self.history.is_empty() {
                self.history.truncate(self.position + 1);
            }
            self.history.push(url.clone());
            self.position = self.history.len() - 1;
        }
        // Going back, forward or reloading returns to where the page was left; a new
        // navigation starts at the top, even to the address already shown.
        if !self.url.is_empty() {
            if self.left_at.len() >= 64 {
                self.left_at.clear();
            }
            self.left_at.insert(self.url.clone(), self.scroll);
        }
        self.restore = if record {
            self.left_at.remove(&url);
            None
        } else {
            self.left_at.get(&url).copied()
        };
        self.url = url;
        if let Some(video) = &mut self.video {
            video.pause();
        }
        self.generation += 1;
        self.loading = true;
    }
    fn accept(&mut self, generation: u64, result: std::result::Result<Page, String>) -> bool {
        if self.generation != generation {
            return false;
        }
        self.loading = false;
        self.before_navigation = None;
        self.image = None;
        self.video = None;
        self.scroll = 0;
        self.horizontal = 0;
        self.link = 0;
        let restore = self.restore.take();
        if let (Ok(page), Some(row)) = (&result, restore) {
            self.scroll = row.min(page.lines.len().saturating_sub(1).min(u16::MAX as usize) as u16);
        }
        if let Ok(page) = &result {
            if !page.url.is_empty() {
                self.url = page.url.clone();
                if let Some(entry) = self.history.get_mut(self.position) {
                    *entry = self.url.clone();
                }
            }
        }
        self.page = result.unwrap_or_else(|e| message(&view::load_failure(&e)));
        true
    }
}
fn message(text: &str) -> Page {
    Page {
        version: 1,
        lines: clean(text).lines().map(str::to_owned).collect(),
        ..Page::default()
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Browse,
    Address,
    Find,
    Settings,
    SettingValue,
    Form,
    Hints,
    Diagnostics,
    Help,
    History,
    Downloads,
    Images,
    ImageView,
    Videos,
    VideoView,
}
enum Task {
    Load,
    PreviewImage { token: u64 },
    PreviewVideo { token: u64 },
    ResizeImage { preview: Option<u64> },
    Worker(crate::protocol::Command),
    Activate { closed: Option<u64> },
    Loaded(Box<Result<crate::network::Document>>),
}
enum After {
    Navigate(String, String),
    Download(String, String, String),
    Submit(String, crate::network::Submission, Option<usize>),
}
struct Request {
    task: Task,
    after: Option<After>,
    id: u64,
    generation: u64,
    url: String,
    width: usize,
    height: usize,
    javascript: bool,
    initiator: Option<String>,
    submission: Option<crate::network::Submission>,
}
impl Request {
    fn operation(tab: &Tab, task: Task, after: Option<After>) -> Self {
        Self {
            id: tab.id,
            generation: tab.generation,
            url: String::new(),
            width: 0,
            height: 0,
            javascript: false,
            initiator: None,
            submission: None,
            task,
            after,
        }
    }
}
struct Response {
    video_preview: bool,
    video: Option<std::sync::Arc<crate::video::Clip>>,
    download: Option<i64>,
    preview: Option<u64>,
    id: u64,
    generation: u64,
    result: std::result::Result<crate::protocol::Reply, String>,
    navigation: bool,
    acknowledged: Vec<crate::protocol::FieldUpdate>,
    after: Option<After>,
}
/// One label per tab: its number, the page title (or address) and a spinner while it loads.
fn tab_labels(tabs: &[Tab], active: usize, spinner: &str) -> Vec<String> {
    tabs.iter()
        .enumerate()
        .map(|(i, t)| {
            let title = if !t.page.title.is_empty() {
                t.page.title.as_str()
            } else if t.url.is_empty() {
                "New tab"
            } else {
                t.url.as_str()
            };
            format!(
                "{}{}: {}{}",
                if i == active { "> " } else { "" },
                i + 1,
                title,
                if t.loading { spinner } else { "" }
            )
        })
        .collect()
}
/// Make `next` the active tab, as F6 does. False when the load queue refused the switch.
fn switch_tab(
    tx: &mpsc::SyncSender<Request>,
    tabs: &mut [Tab],
    active: &mut usize,
    next: usize,
    width: usize,
    status: &mut String,
) -> bool {
    if next >= tabs.len() || (next != *active && !activate_tab(tx, &tabs[next], None, status)) {
        return false;
    }
    *active = next;
    if !tabs[next].page.url.is_empty() {
        send_command(
            tx,
            &mut tabs[next],
            crate::protocol::Command::Resize { width },
            None,
        );
    }
    true
}
fn activate_tab(
    tx: &mpsc::SyncSender<Request>,
    tab: &Tab,
    closed: Option<u64>,
    status: &mut String,
) -> bool {
    if tx
        .try_send(Request::operation(tab, Task::Activate { closed }, None))
        .is_err()
    {
        *status = "Load queue full; try switching tabs again.".into();
        return false;
    }
    true
}
fn send_command(
    tx: &mpsc::SyncSender<Request>,
    tab: &mut Tab,
    command: crate::protocol::Command,
    after: Option<After>,
) -> bool {
    if tab.loading
        || (tab.busy
            && matches!(
                command,
                crate::protocol::Command::Tick { .. } | crate::protocol::Command::Resize { .. }
            ))
    {
        return false;
    }
    if tx
        .try_send(Request::operation(tab, Task::Worker(command), after))
        .is_ok()
    {
        tab.outstanding += 1;
        tab.busy = true;
        true
    } else {
        false
    }
}

/// How a browsing session ended: quit, or the reader asked to open this page again in Expanded
/// mode, which needs a new process because the sandbox and its budgets are fixed at start.
pub enum Exit {
    Quit,
    Expanded(String),
}
pub fn run<B: Backend<Error = std::io::Error>>(
    terminal: &mut Terminal<B>,
    db: &Connection,
    profile: &str,
    initial: Option<String>,
    resource_mode: Option<crate::limits::ResourceMode>,
) -> Result<Exit> {
    let mut reopen = None::<String>;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS page_metadata(url TEXT PRIMARY KEY,title TEXT NOT NULL)",
    )?;
    let depth = crate::terminal::Depth::detect();
    let config_path = crate::config::path(profile)?;
    let mut settings = crate::config::load(&config_path)?;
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
    let mut setting_index = 0usize;
    let broker =
        crate::network::Broker::new(&crate::root()?.join(profile), effective_limits.clone())?;
    let cookies = broker.cookies();
    let mut confirm_clear_cookies = false;
    let download_manager =
        crate::downloads::Manager::new(&crate::root()?.join(profile), cookies.clone())?;
    let downloads = download_manager.handle.clone();
    let (tx, responses) = loader::start(broker, downloads.clone())?;
    let mut tabs = vec![Tab::home(1, profile)];
    let mut active = 0usize;
    let mut next_id = 2;
    let mut mode = Mode::Address;
    let mut input = String::new();
    // The address box was filled with the page's own address and is all selected: the next
    // character replaces it, Backspace clears it, Right or End keeps it for editing.
    let mut address_selected = false;
    // Bytes of the address after the caret, so that typing leaves it where it is.
    let mut caret = 0usize;
    let mut status = String::new();
    let mut pending =
        initial.or_else(|| (!settings.homepage.is_empty()).then(|| settings.homepage.clone()));
    let mut record = true;
    let mut query = String::new();
    let mut editor = crate::forms::Editor::default();
    let mut pending_submission = None;
    let mut pending_initiator: Option<String> = None;
    let mut activation: Option<usize> = None;
    // A link the reader asked to open in a tab of its own, without running the page's click handlers.
    let mut open_new: Option<usize> = None;
    let mut last_tick = std::time::Instant::now();
    let mut download_selected = 0usize;
    let mut downloads_return = Mode::Browse;
    let mut image_selected = 0usize;
    let mut video_selected = 0usize;
    let mut player = crate::player::Player::default();
    let mut preview_video = None::<crate::video::Playback>;
    let mut preview_video_url = String::new();
    let mut preview_token = 0u64;
    let mut preview_frame = None::<metis_engine::media::Frame>;
    let mut preview_loading = false;
    let mut diagnostic_scroll = 0u16;
    let mut help_scroll = 0u16;
    let mut history = HistoryView::default();
    let mut history_return = Mode::Browse;
    let remote_suggestions = crate::suggestions::Suggestions::new();
    let mut remote_generation = 0;
    let mut remote_due = None::<std::time::Instant>;
    let mut remote_context = (String::new(), false, false);
    let mut suggestion_query = String::new();
    let mut suggestions = Vec::<(String, String)>::new();
    let mut suggestion_selected = None::<usize>;
    let animation_clock = std::time::Instant::now();
    let mut last_size = crossterm::terminal::size().ok();
    loop {
        video_selected = video_selected.min(tabs[active].page.videos.len().saturating_sub(1));
        if let Some(message) = player.failure() {
            status = message;
        }
        if mode != Mode::VideoView {
            preview_video = None;
        }
        if preview_loading && !matches!(mode, Mode::VideoView | Mode::ImageView) {
            preview_token = preview_token.wrapping_add(1);
            preview_loading = false;
        }
        image_selected = image_selected.min(tabs[active].page.images.len().saturating_sub(1));
        let active_id = tabs[active].id;
        for (index, tab) in tabs.iter_mut().enumerate() {
            if index != active || mode != Mode::Browse {
                if let Some(video) = &mut tab.video {
                    video.pause();
                }
            }
        }
        while let Ok(r) = responses.try_recv() {
            if r.video.is_some()
                && r.preview.is_none_or(|token| token == preview_token)
                && tabs
                    .iter()
                    .any(|tab| tab.id == r.id && tab.generation == r.generation)
            {
                // At most one decoded clip is retained across tabs.
                for tab in &mut tabs {
                    if tab.id != r.id && tab.video.take().is_some() {
                        tab.page.lines = vec![
                            "Preview cache released to limit memory. Press r to reload this video."
                                .into(),
                        ];
                    }
                }
            }
            // Request accounting spans navigation generations. A stale reply must
            // still release its slot, while its page/state remains ignored.
            if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == r.id) {
                tab.outstanding = tab.outstanding.saturating_sub(1);
                tab.busy = tab.outstanding > 0;
            }
            if let Some(t) = tabs
                .iter_mut()
                .find(|t| t.id == r.id && t.generation == r.generation)
            {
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
                                    t.scroll = 0;
                                    t.horizontal = 0;
                                    t.link = 0;
                                    t.dirty_fields.clear();
                                }
                            }
                        }
                        let returned_frame = reply.frame.take();
                        if let Some(token) = r.preview {
                            if token == preview_token && t.id == active_id {
                                preview_loading = false;
                                if let Some(clip) = r.video {
                                    preview_video = Some(crate::video::Playback::new(clip));
                                    mode = Mode::VideoView;
                                    status = "Video ready · Esc returns".into();
                                } else if let Some(frame) = returned_frame {
                                    preview_frame = Some(frame);
                                    mode = Mode::ImageView;
                                    status = "Image ready · Esc returns".into();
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
                                    t.page = page;
                                }
                            }
                            t.loading = false;
                            if let Some(previous) = t.before_navigation.take() {
                                t.url = previous.url;
                                t.history = previous.history;
                                t.position = previous.position;
                            }
                            if t.id == active_id {
                                status = format!("Download #{id} queued · F7 downloads");
                                downloads_return = if t.url.is_empty() {
                                    Mode::Address
                                } else {
                                    Mode::Browse
                                };
                                mode = Mode::Downloads;
                                download_selected = 0;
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
                                    if let Ok(url) = resolve_form(t, &form.action) {
                                        *target = url.to_string();
                                    }
                                } else {
                                    after = None;
                                }
                            }
                            if blocked_submit {
                                after = None;
                                status = "Form action blocked or unsupported".into();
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

                            if t.id == active_id {
                                status = if let Some(warning) = page
                                    .warnings
                                    .iter()
                                    .rev()
                                    .find(|warning| warning.starts_with("Navigation blocked:"))
                                {
                                    warning.clone()
                                } else if view::player_refused(&page.lines) {
                                    "The page's own video player cannot run in Metis · p plays this page in mpv, t in this terminal"
                                        .into()
                                } else if page.warnings.is_empty() {
                                    "Loaded".into()
                                } else if effective_limits.mode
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
                                db.execute("INSERT INTO page_metadata VALUES(?1,?2) ON CONFLICT(url) DO UPDATE SET title=excluded.title", params![if page.url.is_empty(){&t.url}else{&page.url}, page.title])?;
                                t.accept(r.generation, Ok(page));
                                t.image = returned_frame;
                                t.video = r.video.map(crate::video::Playback::new);
                                db.execute(
                                    "INSERT INTO history VALUES(?1,unixepoch())",
                                    params![t.url],
                                )?;
                            } else {
                                if !reply.commits.is_empty() {
                                    db.execute("INSERT INTO page_metadata VALUES(?1,?2) ON CONFLICT(url) DO UPDATE SET title=excluded.title",params![t.url,page.title])?;
                                    db.execute(
                                        "INSERT INTO history VALUES(?1,unixepoch())",
                                        params![t.url],
                                    )?;
                                }
                                t.page = page;
                                t.link = t.link.min(t.page.links.len().saturating_sub(1));
                                if let Some((index, line)) = t.page.focus.and_then(|index| {
                                    t.page.links.get(index).map(|link| (index, link.line))
                                }) {
                                    t.link = index;
                                    // Keep the field below its form entry on screen too.
                                    t.scroll = focus_scroll(
                                        &t.page,
                                        t.scroll,
                                        line,
                                        FOCUS_CONTEXT,
                                        terminal.size()?.height.saturating_sub(6),
                                    );
                                }
                            }
                        }
                        if !reply.prevented && after.is_some() {
                            t.deferred = after;
                        }
                    }
                    Err(error) => {
                        if let Some(token) = r.preview {
                            if token == preview_token && t.id == active_id {
                                preview_loading = false;
                                preview_frame = None;
                                status = format!(
                                    "{} preview failed: {error}",
                                    if r.video_preview { "Video" } else { "Image" }
                                );
                                mode = if r.video_preview {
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
                        if t.id == active_id {
                            status = match view::explain(&error) {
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
        if let Some(index) = open_new.take() {
            let t = &tabs[active];
            match t.page.links.get(index) {
                Some(link)
                    if link.form.is_none()
                        && !link.click_only
                        && link.download.is_none()
                        && !link.target.is_empty() =>
                {
                    let base = if t.page.base_url.is_empty() {
                        &t.url
                    } else {
                        &t.page.base_url
                    };
                    let target = url::Url::parse(base)
                        .and_then(|base| base.join(&link.target))
                        .ok()
                        .and_then(|target| crate::normalize_address(target.as_str()).ok());
                    match target {
                        None => status = "This link cannot be opened in a tab.".into(),
                        Some(_) if tabs.len() == effective_limits.max_tabs => {
                            status = format!(
                                "Maximum {} tabs for this profile.",
                                effective_limits.max_tabs
                            );
                        }
                        Some(target) => {
                            let source = t.url.clone();
                            let new_tab = Tab::home(next_id, profile);
                            if activate_tab(&tx, &new_tab, None, &mut status) {
                                tabs.push(new_tab);
                                next_id += 1;
                                active = tabs.len() - 1;
                                pending = Some(target);
                                pending_initiator = Some(source);
                            }
                        }
                    }
                }
                Some(_) => status = "Only plain links open in a new tab.".into(),
                None => {}
            }
        }
        if let Some(index) = activation.take() {
            let t = &mut tabs[active];
            if let Some(link) = t.page.links.get(index) {
                t.link = index;
                if let Some(form) = link.form {
                    if t.page.csp {
                        status = "Form blocked by page security policy".into();
                    } else {
                        editor = crate::forms::Editor::new(form);
                        mode = Mode::Form;
                    }
                } else {
                    let target = url::Url::parse(if t.page.base_url.is_empty() {
                        &t.url
                    } else {
                        &t.page.base_url
                    })
                    .and_then(|u| u.join(&link.target))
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
                            &tx,
                            t,
                            crate::protocol::Command::Event {
                                target: node_id,
                                kind: "click".into(),
                                value: None,
                                width,
                            },
                            after,
                        ) {
                            status = "Request queue full; try again".into();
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
                        pending_initiator = Some(t.url.clone());
                        pending = Some(target);
                    }
                }
            } else {
                status = "Link number is not on this page".into();
            }
        }
        if let Some(after) = tabs[active].deferred.take() {
            match after {
                After::Download(url, source, hint) => {
                    let page = &tabs[active].page;
                    if !crate::csp::Policy::new(&tabs[active].url, &page.policies).download() {
                        status = "Downloads blocked by page sandbox policy".into();
                        continue;
                    }
                    match downloads.named(&url, Some(&source), Some(&hint)) {
                        Ok(id) => {
                            status = format!("Download #{id} queued");
                            downloads_return = Mode::Browse;
                            mode = Mode::Downloads;
                            download_selected = 0;
                        }
                        Err(error) => status = format!("Cannot start download: {error:#}"),
                    }
                }
                After::Navigate(url, source) => {
                    pending = Some(url);
                    pending_initiator = Some(source);
                }
                After::Submit(url, submission, _) => {
                    pending = Some(url);
                    pending_initiator = Some(submission.source.clone());
                    pending_submission = Some(submission);
                }
            }
        }
        if let Some(url) = pending.take() {
            match settings.destination(&url) {
                Ok(url) => {
                    let t = &mut tabs[active];
                    let initiator = pending_initiator.take();
                    t.dirty_fields.clear();
                    t.navigate(url, record);
                    t.outstanding = 0;
                    t.busy = false;
                    match tx.try_send(Request {
                        task: Task::Load,
                        after: None,
                        id: t.id,
                        generation: t.generation,
                        url: t.url.clone(),
                        width: terminal.size()?.width as usize,
                        height: terminal.size()?.height.saturating_sub(7) as usize,
                        javascript: settings.javascript,
                        initiator,
                        submission: pending_submission.take(),
                    }) {
                        Ok(()) => status = "Loading…".into(),
                        Err(_) => {
                            t.loading = false;
                            status = "Load queue full; press r to retry.".into();
                        }
                    }
                    mode = Mode::Browse;
                }
                Err(e) => status = e.to_string(),
            }
            record = true;
        }
        if !tabs[active].busy && !tabs[active].loading && !tabs[active].dirty_fields.is_empty() {
            let fields = tabs[active].dirty_fields.values().cloned().collect();
            let width = terminal.size()?.width as usize;
            send_command(
                &tx,
                &mut tabs[active],
                crate::protocol::Command::Fields {
                    fields,
                    submit: None,
                    width,
                },
                None,
            );
        }
        if let Some(width) = tabs[active].reflow {
            if !tabs[active].busy && !tabs[active].loading {
                tabs[active].reflow = None;
                if tabs[active].video.is_some() || mode == Mode::VideoView {
                    // The native raster scales validated samples to the new viewport.
                } else if tabs[active].image.is_some() || mode == Mode::ImageView {
                    let token = (mode == Mode::ImageView).then_some(preview_token);
                    let rows = terminal.size()?.height.saturating_sub(7) as usize;
                    request_media(
                        &tx,
                        &mut tabs[active],
                        Task::ResizeImage { preview: token },
                        String::new(),
                        width,
                        rows,
                    );
                } else {
                    send_command(
                        &tx,
                        &mut tabs[active],
                        crate::protocol::Command::Resize { width },
                        None,
                    );
                }
            }
        }
        if last_tick.elapsed() >= Duration::from_millis(100) && tabs[active].page.has_timers {
            let width = terminal.size()?.width as usize;
            send_command(
                &tx,
                &mut tabs[active],
                crate::protocol::Command::Tick { width },
                None,
            );
            last_tick = std::time::Instant::now();
        }
        let context = (
            settings.suggestion_url.clone(),
            settings.search_suggestions,
            mode == Mode::Address,
        );
        if mode != Mode::Address {
            address_selected = false;
            caret = 0;
        }
        // A prefilled address was not typed, so it is not looked up and is never sent anywhere.
        let typed = if address_selected { "" } else { input.as_str() };
        if typed != suggestion_query || context != remote_context {
            suggestion_query = typed.to_string();
            remote_context = context;
            remote_generation = remote_suggestions.invalidate();
            remote_due = (mode == Mode::Address
                && settings.search_suggestions
                && crate::suggestions::query(typed).is_some())
            .then(|| std::time::Instant::now() + Duration::from_millis(250));
            suggestions = address_suggestions(db, typed)?;
            suggestion_selected = None;
        }
        if remote_due.is_some_and(|due| std::time::Instant::now() >= due) {
            if let Some(query) = crate::suggestions::query(typed) {
                if remote_suggestions.request(crate::suggestions::Job {
                    generation: remote_generation,
                    endpoint: settings.suggestion_url.clone(),
                    query,
                }) {
                    remote_due = None;
                }
            }
        }
        while let Some(reply) = remote_suggestions.poll() {
            if reply.generation == remote_generation
                && mode == Mode::Address
                && settings.search_suggestions
            {
                for phrase in &reply.phrases {
                    if suggestions.len() >= 12 {
                        break;
                    }
                    if !suggestions.iter().any(|(_, target)| target == phrase) {
                        suggestions.push((format!("Search suggestion · {phrase}"), phrase.clone()));
                    }
                }
            }
        }
        let download_rows = downloads.snapshot();
        download_selected = download_selected.min(download_rows.len().saturating_sub(1));
        // The last page ends at the bottom of the viewport; nothing scrolls past it into blank rows.
        {
            let rows = terminal.size()?.height.saturating_sub(6) as usize;
            let limit = tabs[active]
                .page
                .lines
                .len()
                .saturating_sub(rows)
                .min(u16::MAX as usize) as u16;
            tabs[active].scroll = tabs[active].scroll.min(limit);
        }
        let t = &tabs[active];
        crate::terminal::set_title(&view::window_title(&t.page.title, &t.url));
        terminal.draw(|f| {
            let base = match settings.theme {
                crate::config::Theme::Dark => Style::default().fg(Color::White).bg(Color::Black),
                crate::config::Theme::Light => Style::default().fg(Color::Black).bg(Color::White),
                _ => Style::default(),
            };
            f.render_widget(Block::default().style(base), f.area());
            let areas = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Min(1),
                Constraint::Length(2),
            ])
            .split(f.area());
            let spinner = crate::chrome::spinner(
                animation_clock.elapsed().as_millis(),
                settings.ascii_borders || crate::chrome::ascii(),
            );
            let strip = view::tab_strip(&tab_labels(&tabs, active, spinner), active, areas[0].width as usize);
            let dim = Style::default().add_modifier(Modifier::DIM);
            let mut header: Vec<Span> = Vec::new();
            if strip.more_left {
                header.push(Span::styled("‹ ", dim));
            }
            for (n, slot) in strip.slots.iter().enumerate() {
                if n > 0 {
                    header.push(Span::raw(" "));
                }
                let style = if slot.index == active {
                    Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
                } else {
                    Style::default()
                };
                header.push(Span::styled(clean(&slot.text), style));
            }
            if strip.more_right {
                header.push(Span::styled(" ›", dim));
            }
            f.render_widget(Paragraph::new(Line::from(header)), areas[0]);
            let monochrome = settings.theme == crate::config::Theme::Monochrome
                || std::env::var_os("NO_COLOR").is_some();
            let cells = areas[1].width.saturating_sub(3) as usize;
            let (address, caret_cells) = if mode == Mode::Address && !address_selected {
                crate::input::window(&input, caret, cells)
            } else if mode == Mode::Address {
                let shown = crate::input::tail(&input, cells);
                (shown, unicode_width::UnicodeWidthStr::width(shown))
            } else {
                (t.url.as_str(), 0)
            };
            f.render_widget(
                Paragraph::new(address)
                    .style(if address_selected && mode == Mode::Address {
                        Style::default().add_modifier(Modifier::REVERSED)
                    } else {
                        Style::default()
                    })
                    .block(
                    Block::default()
                        .border_set(crate::config::border(settings.ascii_borders))
                        .borders(Borders::ALL)
                        .title(format!(
                            "Metis | {profile} | {capacity_label}{}",
                            if mode == Mode::Address {
                                "Address — Enter opens"
                            } else {
                                "Ctrl+L address"
                            }
                        )),
                ),
                areas[1],
            );
            let page_depth = if monochrome {
                crate::terminal::Depth::Mono
            } else {
                depth
            };
            // Paint in RGB first. Only the finished cell knows both its text and its
            // backdrop, so reduction to the terminal palette happens afterwards.
            let paint_depth = if page_depth == crate::terminal::Depth::Mono {
                page_depth
            } else {
                crate::terminal::Depth::TrueColor
            };
            let mut canvas = Style::default();
            let (canvas_fg, canvas_bg) = canvas_colors(&t.page);
            if let Some(c) = canvas_fg.and_then(|c| paint_depth.color(c)) {
                canvas = canvas.fg(c);
            }
            if let Some(c) = canvas_bg.and_then(|c| paint_depth.color(c)) {
                canvas = canvas.bg(c);
            }
            f.render_widget(Block::default().style(canvas),areas[2]);
            let mut foreground=canvas;foreground.bg=None;
            // A launcher pinned to the corner of the page is drawn at the bottom of the screen
            // whatever the scroll position; the page scrolls in the rows above it.
            let dock = view::dock_rows(&t.page, areas[2].height as usize);
            let flow_height = if dock == 0 {
                areas[2].height
            } else {
                (areas[2].height as usize - dock)
                    .min((t.page.lines.len() - dock).saturating_sub(t.scroll as usize)) as u16
            };
            let mut regions = vec![(ratatui::layout::Rect { height: flow_height, ..areas[2] }, t.scroll as usize)];
            if dock > 0 {
                regions.push((
                    ratatui::layout::Rect {
                        y: areas[2].y + areas[2].height - dock as u16,
                        height: dock as u16,
                        ..areas[2]
                    },
                    t.page.lines.len() - dock,
                ));
            }
            for (region, scroll) in regions {
                if region.height == 0 {
                    continue;
                }
                f.render_widget(crate::page_background::Backgrounds{paints:&t.page.backgrounds,scroll,horizontal:t.horizontal as usize,depth:paint_depth},region);
                f.render_widget(
                    Paragraph::new(visible_lines(
                        &t.page,
                        scroll,
                        region.height as usize,
                        paint_depth,
                        if mode == Mode::Browse && t.image.is_none() { view::marker(&t.page, t.link) } else { None },
                        if mode == Mode::Browse && t.image.is_none() { query.as_str() } else { "" },
                    ))
                    .style(foreground)
                    .scroll((0, t.horizontal)),
                    region,
                );
                f.render_widget(crate::page_background::Borders{paints:&t.page.borders,scroll,horizontal:t.horizontal as usize,depth:paint_depth,ascii:settings.ascii_borders||crate::chrome::ascii()},region);
            }
            page_depth.settle(f.buffer_mut(),areas[2]);
            if let Some(frame)=&t.image {
                let mut image_area=areas[2];
                f.render_widget(Clear,image_area);
                f.render_widget(Paragraph::new(format!("Image preview · {} × {} · D saves image",frame.original_width,frame.original_height)),rect_line(image_area));
                image_area.y=image_area.y.saturating_add(1);image_area.height=image_area.height.saturating_sub(1);
                f.render_widget(crate::media_view::Image{frame,depth:page_depth,ascii:settings.ascii_borders||crate::chrome::ascii()},image_area);
            }
            if let Some(video)=&t.video {
                let mut area=areas[2];f.render_widget(Clear,area);
                f.render_widget(Paragraph::new(video.label()),ratatui::layout::Rect{height:area.height.min(2),..area});
                area.y=area.y.saturating_add(2);area.height=area.height.saturating_sub(2);
                f.render_widget(crate::media_view::Image{frame:video.frame().0,depth:page_depth,ascii:settings.ascii_borders||crate::chrome::ascii()},area);
            }
            if mode == Mode::Address && !suggestions.is_empty() {
                let area = ratatui::layout::Rect::new(
                    areas[2].x,
                    areas[2].y,
                    areas[2].width,
                    (suggestions.len() as u16 + 2).min(areas[2].height),
                );
                let rows: Vec<_> = suggestions
                    .iter()
                    .enumerate()
                    .map(|(i, (label, _))| {
                        Line::from(Span::styled(
                            format!(
                                "{} {}",
                                if suggestion_selected == Some(i) {
                                    ">"
                                } else {
                                    " "
                                },
                                label
                            ),
                            if suggestion_selected == Some(i) {
                                Style::default().add_modifier(Modifier::REVERSED)
                            } else {
                                Style::default()
                            },
                        ))
                    })
                    .collect();
                f.render_widget(Clear, area);
                f.render_widget(
                    Paragraph::new(rows).block(
                        Block::default()
                            .border_set(crate::config::border(settings.ascii_borders))
                            .borders(Borders::ALL)
                            .title("Suggestions · Up/Down select · Enter opens"),
                    ),
                    area,
                );
            }
            if mode == Mode::Diagnostics {
                let mut lines = vec!["Page diagnostics".to_string(),t.url.clone(),format!("{} visible lines · {} links · {} resource references",t.page.lines.len(),t.page.links.len(),t.page.resources.len()),"Esc returns · Up/Down scroll".into(),String::new()];
                lines.insert(3,format!("Resource mode: {} · script/style budget {} bytes",effective_limits.mode,effective_limits.resource_bytes));
                lines.extend(t.page.warnings.iter().enumerate().map(|(i,w)|format!("{}. {w}",i+1)));
                if t.page.warnings.is_empty(){lines.push("No document warnings".into());}
                f.render_widget(NativeNotice{text:&lines.join("\n"),base,scroll:diagnostic_scroll},areas[2]);
            }
            if mode == Mode::Help {
                f.render_widget(NativeNotice{text:view::HELP,base,scroll:help_scroll},areas[2]);
            }
            if t.image.is_none()&&t.page.lines.iter().all(|line|line.trim().is_empty()) && !t.loading && mode==Mode::Browse && !t.url.is_empty() {
                f.render_widget(NativeNotice{text:&empty_page_notice(&t.page),base,scroll:0},areas[2]);
            }
            if mode==Mode::Images {
                f.render_widget(Clear,areas[2]);
                let mut lines=vec![Line::raw("Images in this page · Up/Down select · Enter preview · Esc back"),Line::raw("")];
                let count=areas[2].height.saturating_sub(2)as usize/2;
                let start=image_selected.saturating_sub(count.saturating_sub(1));
                for (index,image)in t.page.images.iter().enumerate().skip(start).take(count.max(1)) {
                    lines.push(Line::styled(format!("{} {}. {}",if index==image_selected{">"}else{" "},index+1,clean(&image.label)),if index==image_selected{Style::default().add_modifier(Modifier::REVERSED)}else{Style::default()}));
                    lines.push(Line::raw(format!("    {}",if image.target.starts_with("data:"){"Inline image".into()}else{image.target.chars().take(180).collect::<String>()})));
                }
                if t.page.images.is_empty(){lines.push(Line::raw("No image references in the current document"));}
                f.render_widget(Paragraph::new(lines),areas[2]);
            }
            if mode==Mode::Videos {
                f.render_widget(Clear,areas[2]);
                let mut lines=vec![Line::raw("Videos in this page · Up/Down select · Enter preview · p mpv · t here · Esc back"),Line::raw("")];
                let count=areas[2].height.saturating_sub(2)as usize/2;
                let start=video_selected.saturating_sub(count.saturating_sub(1));
                for (index,image)in t.page.videos.iter().enumerate().skip(start).take(count.max(1)) {
                    lines.push(Line::styled(format!("{} {}. {}",if index==video_selected{">"}else{" "},index+1,clean(&image.label)),if index==video_selected{Style::default().add_modifier(Modifier::REVERSED)}else{Style::default()}));
                    lines.push(Line::raw(format!("    {}",if image.target.starts_with("data:"){"Unsupported inline video".into()}else{image.target.chars().take(180).collect::<String>()})));
                }
                if t.page.videos.is_empty(){lines.push(Line::raw("No video references in the current document"));}
                f.render_widget(Paragraph::new(lines),areas[2]);
            }
            if mode==Mode::VideoView {
                let mut area=areas[2];f.render_widget(Clear,area);
                if preview_loading {f.render_widget(Paragraph::new(format!("Loading video… {spinner}\nEsc returns")),area);}
                else if let Some(video)=&preview_video {
                    f.render_widget(Paragraph::new(video.label()),ratatui::layout::Rect{height:area.height.min(2),..area});
                    area.y=area.y.saturating_add(2);area.height=area.height.saturating_sub(2);
                    f.render_widget(crate::media_view::Image{frame:video.frame().0,depth:page_depth,ascii:settings.ascii_borders||crate::chrome::ascii()},area);
                }
            }
            if mode==Mode::ImageView {
                f.render_widget(Clear,areas[2]);
                if preview_loading {
                    f.render_widget(Paragraph::new(format!("Loading image… {spinner}\nEsc returns")),areas[2]);
                }else if let Some(frame)=&preview_frame {
                    let mut area=areas[2];
                    f.render_widget(Paragraph::new(format!("Image preview · {} × {} · Esc returns to images",frame.original_width,frame.original_height)),rect_line(area));
                    area.y=area.y.saturating_add(1);area.height=area.height.saturating_sub(1);
                    f.render_widget(crate::media_view::Image{frame,depth:page_depth,ascii:settings.ascii_borders||crate::chrome::ascii()},area);
                }
            }
            if mode == Mode::Downloads {
                f.render_widget(Clear,areas[2]);
                let mut lines=vec![Line::from("Downloads · F7/Esc close · Up/Down select · c cancels"),Line::from(format!("Saved in {}",downloads.directory().display())),Line::raw("")];
                let visible=areas[2].height.saturating_sub(5)as usize/3;
                let first=download_selected.saturating_sub(visible.saturating_sub(1));
                for (index,job) in download_rows.iter().enumerate().skip(first).take(visible.max(1)) {
                    let state_color=match job.state.as_str(){"Completed"=>Color::LightGreen,"Failed"=>Color::LightRed,"Cancelled"|"Interrupted"=>Color::Yellow,_=>Color::Cyan};
                    let mut style=Style::default();
                    if let Some(color)=page_depth.color(state_color){style=style.fg(color);}
                    if index==download_selected{style=style.add_modifier(Modifier::REVERSED); }
                    lines.push(Line::styled(format!("{} #{} {} · {}",if index==download_selected{">"}else{" "},job.id,clean(&job.name),job.state),style));
                    let progress=if let Some(total)=job.total.filter(|n|*n>0){format!("{:.0}% · {} / {} KiB",job.received as f64/total as f64*100.0,job.received/1024,total/1024)}else{format!("{} KiB",job.received/1024)};
                    let filled=job.total.filter(|n|*n>0).map_or(0,|total|(job.received.saturating_mul(12)/total).min(12)as usize);
                    let (on,off)=if settings.ascii_borders||crate::chrome::ascii(){("#","-")}else{("━","─")};
                    lines.push(Line::raw(format!("    [{}{}] {progress}  {}",on.repeat(filled),off.repeat(12-filled),if job.active(){spinner}else{""})));
                    lines.push(Line::raw(format!("    {}",clean(if !job.error.is_empty(){&job.error}else if !job.path.is_empty(){&job.path}else{&job.url}))));
                }
                if download_rows.is_empty(){lines.push(Line::raw("No downloads yet. Press d on a page/link to save it."));}
                f.render_widget(Paragraph::new(lines),areas[2]);
            }
            if mode == Mode::History {
                f.render_widget(Clear, areas[2]);
                f.render_widget(Paragraph::new(history.lines(areas[2].height as usize, areas[2].width as usize)), areas[2]);
            }
            if mode == Mode::Form {
                editor.draw(f, areas[2], &t.page.forms);
            }
            if matches!(mode, Mode::Settings | Mode::SettingValue) {
                let entries = [
                    format!("Homepage: {}", settings.homepage),
                    format!("Search URL: {}", settings.search_url),
                    format!("Theme: {:?}", settings.theme),
                    format!("ASCII borders: {}", settings.ascii_borders),
                    format!("JavaScript: {}", settings.javascript),
                    format!("Online search suggestions: {} (sends typed searches to provider)", settings.search_suggestions),
                    format!("Suggestion URL: {}", settings.suggestion_url),
                    format!("Resource preset: {} (active: {})",settings.limits.mode,effective_limits.mode),
                    if confirm_clear_cookies {
                        "Clear all cookies: sites will sign you out. Enter confirms".into()
                    } else {
                        "Clear all cookies".to_owned()
                    },
                    format!("Mouse: {} (Shift selects text while on)", settings.mouse),
                ];
                let text = if mode == Mode::SettingValue {
                    format!("Edit setting\n\n{input}\n\nEnter saves | Esc cancels")
                } else {
                    format!(
                        "Settings\n\n{}\n\nUp/Down selects | Enter edits | Esc returns",
                        entries
                            .iter()
                            .enumerate()
                            .map(|(i, e)| format!(
                                "{} {}",
                                if i == setting_index { ">" } else { " " },
                                e
                            ))
                            .collect::<Vec<_>>()
                            .join("\n")
                    )
                };
                f.render_widget(Clear, areas[2]);
                f.render_widget(Paragraph::new(text), areas[2]);
            }
            let loading_status = format!("Loading… {spinner}  Fetching and rendering");
            let link = t
                .page
                .links
                .get(t.link)
                .map(|l| format!("[{}] {}", t.link + 1, l.target))
                .unwrap_or_default();
            f.render_widget(
                Paragraph::new(if mode == Mode::Hints {
                    format!("Open link number: {input}\nEnter opens | Esc cancels")
                } else if mode == Mode::Find {
                    format!("Find: {input}\nEnter searches | Esc cancels")
                } else if mode == Mode::History {
                    format!("Type to filter · Up/Down select · Enter opens · Delete removes URL visits\n{}",history.notice)
                } else {
                    format!(
                        "? help | Tab links | i images | v videos | p mpv | F4 history | F7 downloads | {link}\n{}",
                        if t.loading { &loading_status } else { &status }
                    )
                }),
                areas[3],
            );
            // The reading position sits on the second status row, right aligned.
            if mode == Mode::Browse && t.image.is_none() && t.video.is_none() && !t.page.lines.is_empty() && areas[3].height > 1 {
                let place = view::position(t.scroll as usize, t.page.lines.len(), areas[2].height as usize);
                let width = unicode_width::UnicodeWidthStr::width(place.as_str()) as u16;
                if areas[3].width > width + 24 {
                    let slot = ratatui::layout::Rect { x: areas[3].x + areas[3].width - width, y: areas[3].y + 1, width, height: 1 };
                    f.render_widget(Paragraph::new(place).style(Style::default().add_modifier(Modifier::DIM)), slot);
                }
            }
            if mode == Mode::Address && areas[1].width > 2 {
                f.set_cursor_position((
                    areas[1].x
                        + 1
                        + (caret_cells as u16).min(areas[1].width - 3),
                    areas[1].y + 1,
                ));
            } else if mode == Mode::History && areas[2].width > 9 && areas[2].height > 1 {
                let tail = crate::input::tail(&history.filter, areas[2].width.saturating_sub(9) as usize);
                f.set_cursor_position((areas[2].x + 8 + unicode_width::UnicodeWidthStr::width(tail) as u16, areas[2].y + 1));
            }
        })?;
        // A resize is normally an `Event::Resize`, but a sandbox or multiplexer may not forward
        // SIGWINCH; an idle tick therefore also compares the terminal size with the last one seen.
        let event = if event::poll(Duration::from_millis(50))? {
            event::read()?
        } else {
            match crossterm::terminal::size() {
                Ok(now) if last_size.is_some_and(|last| last != now) => Event::Resize(now.0, now.1),
                _ => continue,
            }
        };
        if let Event::Resize(width, height) = event {
            last_size = Some((width, height));
            if !tabs[active].page.url.is_empty() {
                tabs[active].reflow = Some(width as usize);
            } else if tabs[active].url.is_empty() && tabs[active].page.title == "Metis home" {
                tabs[active].page = crate::chrome::home(profile);
                tabs[active].scroll = 0;
                tabs[active].horizontal = 0;
            }
            continue;
        }
        if let Event::Paste(text) = &event {
            if matches!(
                mode,
                Mode::Address | Mode::Find | Mode::SettingValue | Mode::Hints
            ) {
                if mode == Mode::Address {
                    if std::mem::take(&mut address_selected) {
                        input.clear();
                        caret = 0;
                    }
                    caret = crate::input::insert(&mut input, caret, text);
                } else {
                    crate::input::append(&mut input, text, 8192);
                }
            } else if mode == Mode::Form {
                editor.paste(text);
            } else if mode == Mode::History {
                crate::input::append(&mut history.filter, text, 512);
                history.refilter(db)?;
            }
            continue;
        }
        if let Event::Mouse(pointer) = event {
            use crossterm::event::{MouseButton, MouseEventKind};
            // Rows: tab strip, three address rows, then the page, then two status rows.
            let height = terminal.size()?.height;
            let (top, bottom) = (4u16, height.saturating_sub(2));
            let inside = pointer.row >= top && pointer.row < bottom;
            let wheel: isize = match pointer.kind {
                MouseEventKind::ScrollDown => 3,
                MouseEventKind::ScrollUp => -3,
                _ => 0,
            };
            // Like F6, a tab click works from every mode and ends whatever was being edited.
            if pointer.kind == MouseEventKind::Down(MouseButton::Left) && pointer.row == 0 {
                let width = terminal.size()?.width as usize;
                let strip = view::tab_strip(&tab_labels(&tabs, active, "*"), active, width);
                if let Some(next) = view::tab_at(&strip, usize::from(pointer.column)) {
                    if switch_tab(&tx, &mut tabs, &mut active, next, width, &mut status) {
                        mode = Mode::Browse;
                    }
                }
                continue;
            }
            let t = &mut tabs[active];
            match mode {
                Mode::Help => help_scroll = view::scrolled(help_scroll, wheel, usize::MAX),
                Mode::Diagnostics => {
                    diagnostic_scroll = view::scrolled(diagnostic_scroll, wheel, usize::MAX)
                }
                Mode::Browse if t.image.is_none() && t.video.is_none() => match pointer.kind {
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
                        let row = usize::from(pointer.row - top);
                        let viewport = usize::from(bottom - top);
                        let dock = view::dock_rows(&t.page, viewport);
                        let line = if dock > 0 && row >= viewport - dock {
                            t.page.lines.len() - dock + (row - (viewport - dock))
                        } else {
                            usize::from(t.scroll) + row
                        };
                        let column = usize::from(pointer.column) + usize::from(t.horizontal);
                        if let Some(index) = view::link_at(&t.page, line, column) {
                            t.link = index;
                            activation = Some(index);
                        }
                    }
                    MouseEventKind::Down(MouseButton::Left) if (1..top).contains(&pointer.row) => {
                        mode = Mode::Address;
                        open_address(&mut input, &mut address_selected, &mut caret, &tabs[active]);
                    }
                    _ => {}
                },
                _ => {}
            }
            continue;
        }
        let Event::Key(key) = event else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if ctrl && key.code == KeyCode::Char('c') {
            break;
        }
        if key.code == KeyCode::F(7) {
            if mode == Mode::Downloads {
                mode = downloads_return;
            } else {
                downloads_return = mode;
                mode = Mode::Downloads;
                download_selected = 0;
            }
            continue;
        }
        if key.code == KeyCode::F(8) {
            mode = if mode == Mode::Diagnostics {
                Mode::Browse
            } else {
                Mode::Diagnostics
            };
            diagnostic_scroll = 0;
            continue;
        }
        if key.code == KeyCode::F(1) && matches!(mode, Mode::Browse | Mode::Help) {
            mode = if mode == Mode::Help {
                Mode::Browse
            } else {
                Mode::Help
            };
            help_scroll = 0;
            continue;
        }
        if mode == Mode::Help {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q' | '?') => mode = Mode::Browse,
                KeyCode::Down | KeyCode::Char('j') => help_scroll = help_scroll.saturating_add(1),
                KeyCode::Up | KeyCode::Char('k') => help_scroll = help_scroll.saturating_sub(1),
                _ => {}
            }
            continue;
        }
        if mode == Mode::Diagnostics {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => mode = Mode::Browse,
                KeyCode::Down | KeyCode::Char('j') => {
                    diagnostic_scroll = diagnostic_scroll.saturating_add(1)
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    diagnostic_scroll = diagnostic_scroll.saturating_sub(1)
                }
                _ => {}
            }
            continue;
        }
        if key.code == KeyCode::F(4) || ctrl && key.code == KeyCode::Char('h') {
            if mode == Mode::History {
                mode = history_return;
            } else {
                history_return = if matches!(
                    mode,
                    Mode::Downloads
                        | Mode::Images
                        | Mode::ImageView
                        | Mode::Videos
                        | Mode::VideoView
                ) {
                    Mode::Browse
                } else {
                    mode
                };
                history = HistoryView::default();
                history.refresh(db)?;
                mode = Mode::History;
            }
            continue;
        }
        if key.code == KeyCode::F(2) {
            mode = Mode::Settings;
            setting_index = 0;
            continue;
        }
        if ctrl && key.code == KeyCode::Char('l') {
            mode = Mode::Address;
            open_address(&mut input, &mut address_selected, &mut caret, &tabs[active]);
            continue;
        }
        if ctrl && key.code == KeyCode::Char('t') {
            if tabs.len() == effective_limits.max_tabs {
                status = format!(
                    "Maximum {} tabs for this profile.",
                    effective_limits.max_tabs
                );
                continue;
            }
            let new_tab = Tab::home(next_id, profile);
            if !activate_tab(&tx, &new_tab, None, &mut status) {
                continue;
            }
            tabs.push(new_tab);
            next_id += 1;
            active = tabs.len() - 1;
            mode = Mode::Address;
            input.clear();
            address_selected = false;
            caret = 0;
            continue;
        }
        if ctrl && key.code == KeyCode::Char('w') {
            let closed = Some(tabs[active].id);
            if tabs.len() == 1 {
                let new_tab = Tab::home(next_id, profile);
                if !activate_tab(&tx, &new_tab, closed, &mut status) {
                    continue;
                }
                tabs[0] = new_tab;
                next_id += 1;
                mode = Mode::Address;
                input.clear();
                address_selected = false;
                caret = 0;
            } else {
                let next = if active + 1 < tabs.len() {
                    active + 1
                } else {
                    active - 1
                };
                if !activate_tab(&tx, &tabs[next], closed, &mut status) {
                    continue;
                }
                tabs.remove(active);
                active = active.min(tabs.len() - 1);
                mode = Mode::Browse;
            }
            continue;
        }
        if key.code == KeyCode::F(6) || (ctrl && key.code == KeyCode::Tab) {
            let next = if key.modifiers.contains(KeyModifiers::SHIFT) {
                (active + tabs.len() - 1) % tabs.len()
            } else {
                (active + 1) % tabs.len()
            };
            let width = terminal.size()?.width as usize;
            if switch_tab(&tx, &mut tabs, &mut active, next, width, &mut status) {
                mode = Mode::Browse;
            }
            continue;
        }
        if mode == Mode::ImageView {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
                preview_token = preview_token.wrapping_add(1);
                preview_loading = false;
                mode = Mode::Images;
                if !tabs[active].page.url.is_empty() {
                    tabs[active].reflow = Some(terminal.size()?.width as usize);
                }
            }
            continue;
        }
        if mode == Mode::Images {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => mode = Mode::Browse,
                KeyCode::Up | KeyCode::Char('k') => {
                    image_selected = image_selected.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    image_selected =
                        (image_selected + 1).min(tabs[active].page.images.len().saturating_sub(1))
                }
                KeyCode::Enter => {
                    let tab = &mut tabs[active];
                    if let Some(image) = tab.page.images.get(image_selected) {
                        let target = url::Url::parse(if tab.page.base_url.is_empty() {
                            &tab.url
                        } else {
                            &tab.page.base_url
                        })
                        .and_then(|base| base.join(&image.target));
                        match target {
                            Ok(target) => {
                                preview_token = preview_token.wrapping_add(1);
                                let size = terminal.size()?;
                                if request_media(
                                    &tx,
                                    tab,
                                    Task::PreviewImage {
                                        token: preview_token,
                                    },
                                    target.to_string(),
                                    size.width as usize,
                                    size.height.saturating_sub(7) as usize,
                                ) {
                                    preview_loading = true;
                                    preview_frame = None;
                                    mode = Mode::ImageView;
                                }
                            }
                            Err(error) => status = format!("Invalid image URL: {error}"),
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        // `t` always plays here; the other keys prefer a window when there is a desktop.
        let ascii = settings.ascii_borders || crate::chrome::ascii();
        let page_depth = if settings.theme == crate::config::Theme::Monochrome {
            crate::terminal::Depth::Mono
        } else {
            depth
        };
        let place = if key.code == KeyCode::Char('t') {
            crate::player::Place::Terminal {
                depth: page_depth,
                ascii,
            }
        } else {
            crate::player::Place::choose(page_depth, ascii)
        };
        if mode == Mode::Videos {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => mode = Mode::Browse,
                KeyCode::Up | KeyCode::Char('k') => {
                    video_selected = video_selected.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    video_selected =
                        (video_selected + 1).min(tabs[active].page.videos.len().saturating_sub(1))
                }
                KeyCode::Enter => {
                    let tab = &mut tabs[active];
                    if let Some(image) = tab.page.videos.get(video_selected) {
                        let target = url::Url::parse(if tab.page.base_url.is_empty() {
                            &tab.url
                        } else {
                            &tab.page.base_url
                        })
                        .and_then(|base| base.join(&image.target));
                        match target {
                            Ok(target) => {
                                preview_token = preview_token.wrapping_add(1);
                                let size = terminal.size()?;
                                if request_media(
                                    &tx,
                                    tab,
                                    Task::PreviewVideo {
                                        token: preview_token,
                                    },
                                    target.to_string(),
                                    size.width as usize,
                                    size.height.saturating_sub(7) as usize,
                                ) {
                                    preview_loading = true;
                                    preview_video = None;
                                    preview_video_url = target.to_string();
                                    mode = Mode::VideoView;
                                }
                            }
                            Err(error) => status = format!("Invalid video URL: {error}"),
                        }
                    }
                }
                KeyCode::Char('p' | 't') => {
                    let tab = &tabs[active];
                    let target = tab
                        .page
                        .videos
                        .get(video_selected)
                        .map(|v| v.target.as_str());
                    status = play(terminal, &mut player, place, tab, target)?;
                }
                _ => {}
            }
            continue;
        }
        if mode == Mode::VideoView {
            match key.code {
                KeyCode::Char('p' | 't') if !preview_video_url.is_empty() => {
                    // One player at a time: the silent preview stops.
                    if let Some(video) = &mut preview_video {
                        video.pause();
                    }
                    status = play(
                        terminal,
                        &mut player,
                        place,
                        &tabs[active],
                        Some(&preview_video_url),
                    )?;
                }
                KeyCode::Esc | KeyCode::Char('q') => {
                    preview_token = preview_token.wrapping_add(1);
                    preview_loading = false;
                    preview_video = None;
                    mode = Mode::Videos;
                    tabs[active].reflow = Some(terminal.size()?.width as usize);
                }
                KeyCode::Char(' ') => {
                    if let Some(video) = &mut preview_video {
                        video.toggle();
                    }
                }
                KeyCode::Left => {
                    if let Some(video) = &mut preview_video {
                        video.seek(-5.);
                    }
                }
                KeyCode::Right => {
                    if let Some(video) = &mut preview_video {
                        video.seek(5.);
                    }
                }
                KeyCode::Home => {
                    if let Some(video) = &mut preview_video {
                        video.seek(-3600.);
                    }
                }
                KeyCode::Char('D') if !preview_video_url.is_empty() => {
                    match downloads.start(&preview_video_url, Some(&tabs[active].url)) {
                        Ok(id) => {
                            status = format!("Download #{id} queued");
                            downloads_return = Mode::Videos;
                            mode = Mode::Downloads;
                            download_selected = 0;
                        }
                        Err(error) => status = format!("Cannot start download: {error:#}"),
                    }
                }
                _ => {}
            }
            continue;
        }
        if mode == Mode::Downloads {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => mode = downloads_return,
                KeyCode::Down | KeyCode::Char('j') => {
                    download_selected =
                        (download_selected + 1).min(download_rows.len().saturating_sub(1))
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    download_selected = download_selected.saturating_sub(1)
                }
                KeyCode::Char('c') => {
                    if let Some(job) = download_rows.get(download_selected) {
                        downloads.cancel(job.id);
                    }
                }
                _ => {}
            }
            continue;
        }
        if mode == Mode::History {
            match key.code {
                KeyCode::Esc => {
                    if history.filter.is_empty() {
                        mode = history_return;
                    } else {
                        history.filter.clear();
                        history.refilter(db)?;
                        history.notice = "Filter cleared · Esc closes history".into();
                    }
                }
                KeyCode::Char('u') if ctrl => {
                    history.filter.clear();
                    history.refilter(db)?;
                }
                KeyCode::Backspace => {
                    crate::input::backspace(&mut history.filter);
                    history.refilter(db)?;
                }
                KeyCode::Up | KeyCode::BackTab => {
                    history.selected = history.selected.saturating_sub(1)
                }
                KeyCode::Down | KeyCode::Tab => {
                    history.selected =
                        (history.selected + 1).min(history.rows.len().saturating_sub(1))
                }
                KeyCode::Home => history.selected = 0,
                KeyCode::End => history.selected = history.rows.len().saturating_sub(1),
                KeyCode::PageUp => {
                    history.selected = history.selected.saturating_sub(
                        history.visible_rows(terminal.size()?.height.saturating_sub(6) as usize),
                    )
                }
                KeyCode::PageDown => {
                    history.selected = (history.selected
                        + history.visible_rows(terminal.size()?.height.saturating_sub(6) as usize))
                    .min(history.rows.len().saturating_sub(1))
                }
                KeyCode::Delete
                    if !ctrl && !alt && !key.modifiers.contains(KeyModifiers::SHIFT) =>
                {
                    history.delete_selected(db)?
                }
                KeyCode::F(5) => history.refresh(db)?,
                KeyCode::Enter => {
                    if let Some(row) = history.rows.get(history.selected) {
                        pending = Some(row.url.clone());
                        pending_initiator = None;
                        mode = Mode::Browse;
                    }
                }
                KeyCode::Char(c) if !ctrl && !alt => {
                    crate::input::append(&mut history.filter, &c.to_string(), 512);
                    history.refilter(db)?;
                }
                _ => {}
            }
            continue;
        }
        if mode == Mode::Form {
            let t = &mut tabs[active];
            let before: std::collections::BTreeMap<_, _> = t
                .page
                .forms
                .get(editor.form)
                .map(|f| f.updates())
                .unwrap_or_default()
                .into_iter()
                .map(|f| (f.target, f))
                .collect();
            let outcome = editor.key(key, &mut t.page.forms);
            for update in t
                .page
                .forms
                .get(editor.form)
                .map(|f| f.updates())
                .unwrap_or_default()
            {
                if before.get(&update.target) != Some(&update) {
                    t.dirty_fields.insert(update.target, update);
                }
            }
            match outcome {
                crate::forms::Outcome::Cancel => mode = Mode::Browse,
                crate::forms::Outcome::Continue => {}
                crate::forms::Outcome::Submit => {
                    if let Some(form) = t.page.forms.get(editor.form) {
                        match resolve_form(t, &form.action) {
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
                                        &tx,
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
                                        mode = Mode::Browse;
                                    } else {
                                        editor.message = "Request queue full; try again".into();
                                    }
                                } else {
                                    t.deferred =
                                        Some(After::Submit(target.to_string(), submission, None));
                                    mode = Mode::Browse;
                                }
                            }
                            Err(_) => editor.message = "Invalid form action URL".into(),
                        }
                    }
                }
            }
            continue;
        }
        let confirmed_clear = std::mem::take(&mut confirm_clear_cookies);
        if mode == Mode::Settings {
            match key.code {
                KeyCode::Enter if setting_index == 8 => {
                    if confirmed_clear {
                        status = match cookies.clear(db) {
                            Ok(()) => "Cookies cleared".into(),
                            Err(e) => format!("Cookies were not cleared: {e:#}"),
                        };
                    } else {
                        confirm_clear_cookies = true;
                    }
                }
                KeyCode::Esc => mode = Mode::Browse,
                KeyCode::Up | KeyCode::Char('k') => setting_index = setting_index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => setting_index = (setting_index + 1).min(9),
                KeyCode::Enter => {
                    match setting_index {
                        0 | 1 | 6 => {
                            mode = Mode::SettingValue;
                            input = if setting_index == 0 {
                                settings.homepage.clone()
                            } else if setting_index == 1 {
                                settings.search_url.clone()
                            } else {
                                settings.suggestion_url.clone()
                            };
                        }
                        2 => {
                            settings.theme = match settings.theme {
                                crate::config::Theme::Auto => crate::config::Theme::Dark,
                                crate::config::Theme::Dark => crate::config::Theme::Light,
                                crate::config::Theme::Light => crate::config::Theme::Monochrome,
                                crate::config::Theme::Monochrome => crate::config::Theme::Auto,
                            };
                        }
                        3 => settings.ascii_borders = !settings.ascii_borders,
                        4 => settings.javascript = !settings.javascript,
                        5 => settings.search_suggestions = !settings.search_suggestions,
                        7 => {
                            let next =
                                if settings.limits.mode == crate::limits::ResourceMode::Standard {
                                    crate::limits::ResourceMode::Expanded
                                } else {
                                    crate::limits::ResourceMode::Standard
                                };
                            let tabs = settings.limits.max_tabs;
                            settings.limits = crate::limits::Limits::for_mode(next);
                            settings.limits.max_tabs = tabs;
                        }
                        9 => {
                            settings.mouse = !settings.mouse;
                            crate::terminal::set_mouse(settings.mouse);
                        }
                        _ => {}
                    }
                    if mode == Mode::Settings {
                        status = match crate::config::save(&config_path, &settings) {
                            Ok(()) if setting_index == 7 => {
                                "Resource preset saved; reopen this profile to apply".into()
                            }
                            Ok(()) => "Settings saved".into(),
                            Err(e) => e.to_string(),
                        };
                    }
                }
                _ => {}
            }
            continue;
        }
        if mode != Mode::Browse {
            match key.code {
                KeyCode::Down if mode == Mode::Address && !suggestions.is_empty() => {
                    suggestion_selected =
                        Some(suggestion_selected.map_or(0, |i| (i + 1).min(suggestions.len() - 1)));
                }
                KeyCode::Up if mode == Mode::Address => {
                    suggestion_selected = suggestion_selected.and_then(|i| i.checked_sub(1));
                }
                KeyCode::Tab if mode == Mode::Address => {
                    if let Some((_, target)) = suggestion_selected.and_then(|i| suggestions.get(i))
                    {
                        input = target.clone();
                        caret = 0;
                    }
                }
                KeyCode::Esc => {
                    mode = if mode == Mode::SettingValue {
                        Mode::Settings
                    } else {
                        Mode::Browse
                    }
                }
                KeyCode::Left if mode == Mode::Address && !alt => {
                    caret = if std::mem::take(&mut address_selected) {
                        input.len()
                    } else {
                        crate::input::left(&input, caret)
                    };
                }
                KeyCode::Right if mode == Mode::Address && !alt => {
                    caret = if std::mem::take(&mut address_selected) {
                        0
                    } else {
                        crate::input::right(&input, caret)
                    };
                }
                KeyCode::Home if mode == Mode::Address => {
                    address_selected = false;
                    caret = input.len();
                }
                KeyCode::End if mode == Mode::Address => {
                    address_selected = false;
                    caret = 0;
                }
                KeyCode::Delete if mode == Mode::Address => {
                    if std::mem::take(&mut address_selected) {
                        input.clear();
                        caret = 0;
                    } else {
                        caret = crate::input::delete_at(&mut input, caret);
                    }
                }
                KeyCode::Backspace => {
                    if mode == Mode::Address {
                        if std::mem::take(&mut address_selected) {
                            input.clear();
                            caret = 0;
                        } else {
                            caret = crate::input::backspace_at(&mut input, caret);
                        }
                    } else {
                        crate::input::backspace(&mut input);
                    }
                }
                KeyCode::Char(c) if !ctrl && !alt => {
                    if mode == Mode::Address {
                        if std::mem::take(&mut address_selected) {
                            input.clear();
                            caret = 0;
                        }
                        caret = crate::input::insert(&mut input, caret, c.encode_utf8(&mut [0; 4]));
                    } else {
                        crate::input::append(&mut input, c.encode_utf8(&mut [0; 4]), 8192);
                    }
                }
                KeyCode::Enter => {
                    if mode == Mode::Hints {
                        match input.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) {
                            Some(index) => activation = Some(index),
                            None => status = "Enter a valid link number".into(),
                        };
                        mode = Mode::Browse;
                    } else if mode == Mode::SettingValue {
                        let mut candidate = settings.clone();
                        if setting_index == 0 {
                            candidate.homepage = input.clone();
                        } else if setting_index == 1 {
                            candidate.search_url = input.clone();
                        } else {
                            candidate.suggestion_url = input.clone();
                        }
                        match crate::config::save(&config_path, &candidate) {
                            Ok(()) => {
                                settings = candidate;
                                mode = Mode::Settings;
                                status = "Settings saved".into();
                            }
                            Err(e) => status = e.to_string(),
                        }
                    } else if mode == Mode::Address {
                        pending_initiator = None;
                        pending = Some(
                            suggestion_selected
                                .and_then(|i| suggestions.get(i))
                                .map(|(_, target)| target.clone())
                                .unwrap_or_else(|| input.clone()),
                        );
                    } else {
                        query = input.clone();
                        find(&mut tabs[active], &query, false, &mut status);
                        mode = Mode::Browse;
                    }
                }
                _ => {}
            }
            continue;
        }
        let tab_count = tabs.len();
        let t = &mut tabs[active];
        if let Some(video) = &mut t.video {
            match key.code {
                KeyCode::Char(' ') => {
                    video.toggle();
                    continue;
                }
                KeyCode::Left => {
                    video.seek(-5.);
                    continue;
                }
                KeyCode::Right => {
                    video.seek(5.);
                    continue;
                }
                KeyCode::Home => {
                    video.seek(-3600.);
                    continue;
                }
                _ => {}
            }
        }
        match key.code {
            KeyCode::Char('v') => {
                video_selected = 0;
                mode = Mode::Videos;
            }
            KeyCode::Char('p' | 't') if !ctrl => {
                status = play(terminal, &mut player, place, t, None)?
            }
            KeyCode::Char('P') if !ctrl => {
                let link = t
                    .page
                    .links
                    .get(t.link)
                    .filter(|link| link.form.is_none() && !link.click_only)
                    .map(|link| link.target.clone());
                status = match link {
                    Some(link) => play(terminal, &mut player, place, t, Some(&link))?,
                    None => "Select a link with Tab before playing it in mpv".into(),
                };
            }
            KeyCode::Char('i') => {
                image_selected = 0;
                mode = Mode::Images;
            }
            KeyCode::Char('d') | KeyCode::Char('D') if !ctrl && !t.url.is_empty() => {
                let target = if key.code == KeyCode::Char('d') {
                    t.page
                        .links
                        .get(t.link)
                        .filter(|link| link.form.is_none() && !link.click_only)
                        .and_then(|link| {
                            url::Url::parse(if t.page.base_url.is_empty() {
                                &t.url
                            } else {
                                &t.page.base_url
                            })
                            .and_then(|u| u.join(&link.target))
                            .ok()
                        })
                        .map(|u| u.to_string())
                        .unwrap_or_else(|| t.url.clone())
                } else {
                    t.url.clone()
                };
                match downloads.start(&target, Some(&t.url)) {
                    Ok(id) => {
                        status = format!("Download #{id} queued");
                        downloads_return = Mode::Browse;
                        mode = Mode::Downloads;
                        download_selected = 0;
                    }
                    Err(error) => status = format!("Cannot start download: {error:#}"),
                }
            }
            KeyCode::Char('f') if !t.page.forms.is_empty() => {
                if t.page.csp {
                    status = "Form blocked by page security policy".into();
                } else {
                    editor = crate::forms::Editor::new(0);
                    mode = Mode::Form;
                }
            }
            KeyCode::Char('s') | KeyCode::F(2) => {
                mode = Mode::Settings;
                setting_index = 0;
                status.clear();
            }
            KeyCode::Char('q') => break,
            KeyCode::Char('E') if !ctrl => {
                if effective_limits.mode == crate::limits::ResourceMode::Expanded {
                    status = "Already in Expanded mode.".into();
                } else if tab_count > 1 {
                    status =
                        "Close the other tabs first: Expanded mode restarts Metis with this page."
                            .into();
                } else if t.url.is_empty() {
                    status = "Open a page first.".into();
                } else {
                    reopen = Some(t.url.clone());
                    break;
                }
            }
            KeyCode::Char('o') => {
                mode = Mode::Address;
                open_address(&mut input, &mut address_selected, &mut caret, t);
            }
            KeyCode::Left if alt => {
                if t.position > 0 {
                    t.position -= 1;
                    pending = Some(t.history[t.position].clone());
                    record = false;
                }
            }
            KeyCode::Right if alt => {
                if t.position + 1 < t.history.len() {
                    t.position += 1;
                    pending = Some(t.history[t.position].clone());
                    record = false;
                }
            }
            KeyCode::Char('r') if !t.url.is_empty() => {
                pending = Some(t.url.clone());
                record = false;
            }
            KeyCode::Down | KeyCode::Char('j') => t.scroll = t.scroll.saturating_add(1),
            KeyCode::Up | KeyCode::Char('k') => t.scroll = t.scroll.saturating_sub(1),
            KeyCode::Right => t.horizontal = t.horizontal.saturating_add(4),
            KeyCode::Left => t.horizontal = t.horizontal.saturating_sub(4),
            KeyCode::PageDown | KeyCode::Char(' ') => {
                let rows = view::page_rows(terminal.size()?.height.saturating_sub(6), false);
                t.scroll = view::scrolled(t.scroll, rows, t.page.lines.len());
            }
            KeyCode::PageUp => {
                let rows = view::page_rows(terminal.size()?.height.saturating_sub(6), false);
                t.scroll = view::scrolled(t.scroll, -rows, t.page.lines.len());
            }
            KeyCode::Char('d') if ctrl => {
                let rows = view::page_rows(terminal.size()?.height.saturating_sub(6), true);
                t.scroll = view::scrolled(t.scroll, rows, t.page.lines.len());
            }
            KeyCode::Char('u') if ctrl => {
                let rows = view::page_rows(terminal.size()?.height.saturating_sub(6), true);
                t.scroll = view::scrolled(t.scroll, -rows, t.page.lines.len());
            }
            KeyCode::Char('g') | KeyCode::Home => t.scroll = 0,
            KeyCode::Char('G') | KeyCode::End => {
                t.scroll = t.page.lines.len().saturating_sub(1).min(u16::MAX as usize) as u16
            }
            KeyCode::Tab | KeyCode::BackTab if !t.page.links.is_empty() => {
                t.link = if key.code == KeyCode::Tab {
                    (t.link + 1) % t.page.links.len()
                } else {
                    (t.link + t.page.links.len() - 1) % t.page.links.len()
                };
                t.scroll = focus_scroll(
                    &t.page,
                    t.scroll,
                    t.page.links[t.link].line,
                    0,
                    terminal.size()?.height.saturating_sub(6),
                );
            }
            KeyCode::Enter if !t.page.links.is_empty() => activation = Some(t.link),
            KeyCode::Char('O') if !t.page.links.is_empty() => open_new = Some(t.link),
            KeyCode::Char(c) if c.is_ascii_digit() && c != '0' => {
                mode = Mode::Hints;
                input = c.to_string();
            }
            KeyCode::Char('l') => {
                mode = Mode::Hints;
                input.clear();
            }
            KeyCode::Char('/') => {
                mode = Mode::Find;
                input.clear();
            }
            KeyCode::Char('n') => find(t, &query, true, &mut status),
            KeyCode::Char('N') => find_step(t, &query, view::Step::Previous, &mut status),
            // Esc clears the search highlight; an ordinary Esc has nothing else to do here.
            KeyCode::Esc if !query.is_empty() => query.clear(),
            KeyCode::Char('y') if !t.url.is_empty() => {
                crate::terminal::copy(&t.url);
                status = "Address copied to the clipboard.".into();
            }
            KeyCode::Char('b') if !t.url.is_empty() => {
                db.execute("INSERT OR IGNORE INTO bookmarks VALUES(?1)", params![t.url])?;
                status = "Bookmark saved.".into();
            }
            KeyCode::Char('h') | KeyCode::Char('B') => {
                if key.code == KeyCode::Char('h') {
                    history_return = Mode::Browse;
                    history = HistoryView::default();
                    history.refresh(db)?;
                    mode = Mode::History;
                } else {
                    show_bookmarks(t, db)?;
                }
            }
            KeyCode::Char('?') => {
                mode = Mode::Help;
                help_scroll = 0;
            }
            KeyCode::Char('H') => {
                t.image = None;
                t.video = None;
                t.generation += 1;
                t.loading = false;
                t.page = Tab::home(0, profile).page;
                t.scroll = 0;
                t.link = 0;
            }
            _ => {}
        }
    }
    Ok(match reopen {
        Some(url) => Exit::Expanded(url),
        None => Exit::Quit,
    })
}
/// Play in the chosen place. Playing in this terminal returns when the user quits mpv.
fn play<B: Backend<Error = std::io::Error>>(
    terminal: &mut Terminal<B>,
    player: &mut crate::player::Player,
    place: crate::player::Place,
    tab: &Tab,
    target: Option<&str>,
) -> Result<String> {
    let played = crate::player::address(&tab.url, &tab.page.base_url, target).and_then(|address| {
        match place {
            crate::player::Place::Window => player.play(&address),
            crate::player::Place::Terminal { .. } => {
                let outcome = player.play_here(&address, place);
                // The screen was cleared: forget what was drawn last, so that all of it is
                // drawn again. `Terminal::clear` would ask the terminal for its cursor.
                terminal.swap_buffers();
                Ok(outcome?.unwrap_or_else(|| "Back from mpv".into()))
            }
        }
    });
    Ok(played.unwrap_or_else(|error| format!("Cannot play: {error:#}")))
}
/// Rows shown after the control a page moved the focus to.
const FOCUS_CONTEXT: usize = 6;

/// The scroll that keeps a focused link in view. A link in the pinned dock is always on screen,
/// and the page above it scrolls in the rows the dock leaves free.
fn focus_scroll(page: &Page, current: u16, line: usize, context: usize, viewport: u16) -> u16 {
    let dock = view::dock_rows(page, viewport as usize);
    if dock > 0 && line >= page.lines.len() - dock {
        return current;
    }
    link_scroll(
        current,
        line.saturating_add(context),
        viewport.saturating_sub(dock as u16),
        page.lines.len() - dock,
    )
}
fn link_scroll(current: u16, line: usize, viewport: u16, total: usize) -> u16 {
    let height = usize::from(viewport.max(1));
    let maximum = total.saturating_sub(height).min(u16::MAX as usize);
    let start = usize::from(current).min(maximum);
    let line = line.min(total.saturating_sub(1));
    let next = if line < start {
        line
    } else if line >= start + height {
        line.saturating_add(1).saturating_sub(height)
    } else {
        start
    };
    next.min(maximum) as u16
}

fn rect_line(area: ratatui::layout::Rect) -> ratatui::layout::Rect {
    ratatui::layout::Rect {
        height: area.height.min(1),
        ..area
    }
}
fn image_page(frame: &metis_engine::media::Frame, url: String) -> Page {
    Page {
        version: 1,
        title: format!(
            "Image · {} × {}",
            frame.original_width, frame.original_height
        ),
        lines: vec!["Image preview".into()],
        base_url: url.clone(),
        url,
        ..Default::default()
    }
}
fn image_reply_none() -> crate::protocol::Reply {
    crate::protocol::Reply {
        id: 0,
        navigation: None,
        script_http: Vec::new(),
        import_targets: Vec::new(),
        commits: Vec::new(),
        page: None,
        frame: None,
        prevented: false,
        error: None,
    }
}
fn image_reply(frame: metis_engine::media::Frame) -> crate::protocol::Reply {
    crate::protocol::Reply {
        id: 0,
        navigation: None,
        script_http: Vec::new(),
        import_targets: Vec::new(),
        commits: Vec::new(),
        page: None,
        frame: Some(frame),
        prevented: false,
        error: None,
    }
}
fn request_media(
    tx: &mpsc::SyncSender<Request>,
    tab: &mut Tab,
    task: Task,
    url: String,
    width: usize,
    height: usize,
) -> bool {
    let mut request = Request::operation(tab, task, None);
    request.url = url;
    request.width = width;
    request.height = height;
    if tx.try_send(request).is_ok() {
        tab.outstanding += 1;
        tab.busy = true;
        true
    } else {
        false
    }
}
fn show_bookmarks(tab: &mut Tab, db: &Connection) -> Result<()> {
    let mut statement = db.prepare("SELECT b.url,COALESCE(m.title,'') FROM bookmarks b LEFT JOIN page_metadata m ON m.url=b.url ORDER BY b.url LIMIT 200")?;
    let rows = statement
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    tab.generation += 1;
    tab.loading = false;
    tab.image = None;
    tab.video = None;
    tab.scroll = 0;
    tab.link = 0;
    tab.page = message(&format!(
        "Bookmarks — {} sites\nTab selects · Enter opens · / finds · Ctrl+L returns to address bar\n",
        rows.len()
    ));
    for (url, title) in rows {
        tab.page.links.push(Link {
            target: url.clone(),
            form: None,
            node_id: None,
            click_only: false,
            download: None,
            line: tab.page.lines.len(),
        });
        let index = tab.page.links.len();
        tab.page.lines.push(format!(
            "[{index}] {}",
            clean(if title.is_empty() { &url } else { &title })
        ));
        tab.page.lines.push(format!("    {}", clean(&url)));
        tab.page.lines.push(String::new());
    }
    Ok(())
}

struct HistoryEntry {
    url: String,
    title: String,
    date: String,
    visits: i64,
}

#[derive(Default)]
struct HistoryView {
    filter: String,
    rows: Vec<HistoryEntry>,
    selected: usize,
    notice: String,
}
impl HistoryView {
    fn refresh(&mut self, db: &Connection) -> Result<()> {
        let query = self.filter.to_lowercase();
        let mut statement = db.prepare(
            "SELECT h.url,COALESCE(m.title,''),datetime(MAX(h.visited),'unixepoch'),COUNT(*) \
             FROM history h LEFT JOIN page_metadata m ON m.url=h.url \
             GROUP BY h.url ORDER BY MAX(h.visited) DESC,MAX(h.rowid) DESC,h.url",
        )?;
        let entries = statement.query_map([], |row| {
            Ok(HistoryEntry {
                url: row.get(0)?,
                title: row.get(1)?,
                date: row.get(2)?,
                visits: row.get(3)?,
            })
        })?;
        // Filter before applying the visible result cap, so an older matching
        // site remains searchable without collecting the whole history in RAM.
        self.rows.clear();
        for entry in entries {
            let entry = entry?;
            if query.is_empty()
                || entry.title.to_lowercase().contains(&query)
                || entry.url.to_lowercase().contains(&query)
            {
                self.rows.push(entry);
                if self.rows.len() == 200 {
                    break;
                }
            }
        }
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.notice =
            "Ctrl+U clears filter · Esc clears then closes · F4 closes · F5 refreshes".into();
        Ok(())
    }
    fn refilter(&mut self, db: &Connection) -> Result<()> {
        self.selected = 0;
        self.refresh(db)
    }
    fn delete_selected(&mut self, db: &Connection) -> Result<()> {
        let Some(entry) = self.rows.get(self.selected) else {
            return Ok(());
        };
        let url = entry.url.clone();
        let transaction = db.unchecked_transaction()?;
        let removed = transaction.execute("DELETE FROM history WHERE url=?1", params![url])?;
        transaction.execute(
            "DELETE FROM page_metadata WHERE url=?1 AND NOT EXISTS(SELECT 1 FROM bookmarks WHERE bookmarks.url=page_metadata.url)",
            params![url],
        )?;
        transaction.commit()?;
        self.refresh(db)?;
        self.notice = format!(
            "Removed {removed} history visits for {} · Bookmarks are kept",
            clean(&url)
        );
        Ok(())
    }
    fn visible_rows(&self, height: usize) -> usize {
        (height.saturating_sub(4) / 3).max(1)
    }
    fn lines(&self, height: usize, width: usize) -> Vec<Line<'static>> {
        let mut lines = vec![
            Line::from(format!("History — {} sites", self.rows.len())),
            Line::from(format!(
                "Filter: {}",
                crate::input::tail(&self.filter, width.saturating_sub(9))
            )),
            Line::from(
                "Titles and URLs · Latest 200 matching sites · Delete removes all URL visits",
            ),
            Line::raw(""),
        ];
        let visible = self.visible_rows(height);
        let first = self.selected.saturating_sub(visible.saturating_sub(1));
        for (index, entry) in self.rows.iter().enumerate().skip(first).take(visible) {
            let style = if index == self.selected {
                Style::default().add_modifier(Modifier::REVERSED)
            } else {
                Style::default()
            };
            lines.push(Line::styled(
                format!(
                    "{} [{}] {}",
                    if index == self.selected { ">" } else { " " },
                    index + 1,
                    clean(if entry.title.is_empty() {
                        &entry.url
                    } else {
                        &entry.title
                    })
                ),
                style,
            ));
            lines.push(Line::raw(format!("    {}", clean(&entry.url))));
            lines.push(Line::raw(format!(
                "    {} UTC · {} visits",
                entry.date, entry.visits
            )));
        }
        if self.rows.is_empty() {
            lines.push(Line::raw(if self.filter.is_empty() {
                "No history yet. Browse a page to add a visit."
            } else {
                "No history matches this filter."
            }));
        }
        lines
    }
}
/// Start editing the address: the tab's own address, selected, or an empty box on a blank tab.
fn open_address(input: &mut String, selected: &mut bool, caret: &mut usize, tab: &Tab) {
    *caret = 0;
    let shown = tab.url.as_str();
    if shown.is_empty() || tab.page.title == "Metis home" && tab.page.url.is_empty() {
        input.clear();
        *selected = false;
    } else {
        *input = shown.to_string();
        *selected = true;
    }
}
fn address_suggestions(db: &Connection, input: &str) -> Result<Vec<(String, String)>> {
    if input.trim().is_empty() {
        return Ok(Vec::new());
    }
    let needle = input.to_lowercase();
    let mut statement=db.prepare("SELECT h.url,COALESCE(m.title,'') FROM history h LEFT JOIN page_metadata m ON m.url=h.url GROUP BY h.url ORDER BY MAX(h.visited) DESC LIMIT 200")?;
    let mut result = Vec::new();
    for row in statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (url, title) = row?;
        if url.to_lowercase().contains(&needle) || title.to_lowercase().contains(&needle) {
            result.push((
                format!("History · {} · {}", clean(&title), clean(&url)),
                url,
            ));
            if result.len() == 6 {
                break;
            }
        }
    }
    let mut statement = db.prepare("SELECT url FROM bookmarks ORDER BY url LIMIT 200")?;
    for row in statement.query_map([], |r| r.get::<_, String>(0))? {
        let url = row?;
        if result.len() < 8
            && url.to_lowercase().contains(&needle)
            && !result.iter().any(|(_, target)| target == &url)
        {
            result.push((format!("Bookmark · {}", clean(&url)), url));
        }
    }
    result.push((format!("Open / search · {}", clean(input)), input.into()));
    Ok(result)
}
fn resolve_form(tab: &Tab, action: &str) -> std::result::Result<url::Url, url::ParseError> {
    let base = if action.is_empty() || tab.page.base_url.is_empty() {
        &tab.url
    } else {
        &tab.page.base_url
    };
    url::Url::parse(base).and_then(|u| u.join(action))
}
/// Text with no resolved color must stay legible on its own background
/// instead of inheriting the terminal's default foreground (often white).
fn readable_on(background: Color) -> Color {
    let Color::Rgb(r, g, b) = background else {
        return Color::Black;
    };
    let luma = 299 * r as u32 + 587 * g as u32 + 114 * b as u32;
    if luma >= 128_000 {
        Color::Rgb(0, 0, 0)
    } else {
        Color::Rgb(255, 255, 255)
    }
}
/// Page text and backdrop. A page that sets text colors but no background relies
/// on the web's white default; on a dark terminal its dark text would vanish. A
/// page without any colors keeps the terminal's own.
fn canvas_colors(page: &Page) -> (Option<Color>, Option<Color>) {
    let text = color(&page.canvas.color);
    let background = color(&page.canvas.background).or_else(|| {
        // Only pages from the web: Metis's own home page has no address.
        (!page.url.is_empty()
            && (text.is_some() || page.runs.iter().any(|run| run.style.color.is_some())))
        .then_some(Color::Rgb(255, 255, 255))
    });
    (text.or_else(|| background.map(readable_on)), background)
}
fn color(value: &Option<String>) -> Option<Color> {
    let (r, g, b) = metis_engine::colors::rgb(value.as_deref()?)?;
    Some(Color::Rgb(r, g, b))
}
fn visible_lines<'a>(
    page: &'a Page,
    start: usize,
    height: usize,
    depth: crate::terminal::Depth,
    focus: Option<(usize, usize, usize)>,
    find: &str,
) -> Vec<Line<'a>> {
    page.lines
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(index, text)| {
            let mut segments: Vec<(usize, usize, Style)> = Vec::new();
            let mut offset = 0;
            let first = page.runs.partition_point(|r| r.line < index);
            for run in page.runs[first..].iter().take_while(|r| r.line == index) {
                if offset < run.start {
                    segments.push((offset, run.start, Style::default()));
                }
                let mut style = Style::default();
                let run_fg = color(&run.style.color)
                    .or_else(|| color(&run.style.background).map(readable_on));
                if let Some(c) = run_fg.and_then(|c| depth.color(c)) {
                    style = style.fg(c);
                }
                if let Some(c) = color(&run.style.background).and_then(|c| depth.color(c)) {
                    style = style.bg(c);
                }
                if run.style.bold {
                    style = style.add_modifier(Modifier::BOLD);
                }
                segments.push((run.start, run.end, style));
                offset = run.end;
            }
            if offset < text.len() {
                segments.push((offset, text.len(), Style::default()));
            }
            // Search matches get a highlight, then the selected link is drawn in reverse video.
            // Both override whatever colors the page gave the text.
            let found = if find.is_empty() {
                Vec::new()
            } else {
                view::matches(text, find)
            };
            let ranges = found.into_iter().map(|(from, to)| (from, to, true)).chain(
                focus
                    .filter(|(line, ..)| *line == index)
                    .map(|(_, from, to)| (from, to, false)),
            );
            for (from, to, is_match) in ranges {
                segments = segments
                    .into_iter()
                    .flat_map(|(a, b, style)| {
                        if b <= from || a >= to {
                            return vec![(a, b, style)];
                        }
                        let mark = |style: Style| {
                            if !is_match {
                                style.add_modifier(Modifier::REVERSED)
                            } else if depth == crate::terminal::Depth::Mono {
                                style.add_modifier(Modifier::UNDERLINED | Modifier::BOLD)
                            } else {
                                style.fg(Color::Black).bg(Color::Yellow)
                            }
                        };
                        let mut parts = Vec::with_capacity(3);
                        if a < from {
                            parts.push((a, from, style));
                        }
                        parts.push((a.max(from), b.min(to), mark(style)));
                        if b > to {
                            parts.push((to, b, style));
                        }
                        parts
                    })
                    .collect();
            }
            Line::from(
                segments
                    .into_iter()
                    .map(|(a, b, style)| Span::styled(&text[a..b], style))
                    .collect::<Vec<_>>(),
            )
        })
        .collect()
}
fn find(tab: &mut Tab, query: &str, next: bool, status: &mut String) {
    let step = if next {
        view::Step::Next
    } else {
        view::Step::Here
    };
    find_step(tab, query, step, status);
}
fn find_step(tab: &mut Tab, query: &str, step: view::Step, status: &mut String) {
    if query.is_empty() {
        return;
    }
    match view::find_line(&tab.page.lines, query, usize::from(tab.scroll), step) {
        Some(hit) => {
            tab.scroll = hit.line.min(u16::MAX as usize) as u16;
            *status = format!("Found: {query} ({} of {})", hit.ordinal, hit.total);
        }
        None => *status = format!("No match: {query}"),
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn colored_pages_without_a_background_use_the_web_default() {
        let mut page = Page::default();
        assert_eq!(canvas_colors(&page), (None, None));
        page.canvas.color = Some("#333".into());
        // The built-in home page keeps the terminal's background.
        assert_eq!(canvas_colors(&page).1, None);
        page.url = "https://example.com/".into();
        assert_eq!(
            canvas_colors(&page),
            (
                Some(Color::Rgb(51, 51, 51)),
                Some(Color::Rgb(255, 255, 255))
            )
        );
        page.canvas.background = Some("#000".into());
        page.canvas.color = None;
        assert_eq!(
            canvas_colors(&page),
            (Some(Color::Rgb(255, 255, 255)), Some(Color::Rgb(0, 0, 0)))
        );
    }
    #[test]
    fn colorless_text_gets_a_readable_foreground_on_its_background() {
        use ratatui::style::Color;
        assert_eq!(
            super::readable_on(Color::Rgb(255, 255, 255)),
            Color::Rgb(0, 0, 0)
        );
        assert_eq!(
            super::readable_on(Color::Rgb(15, 15, 15)),
            Color::Rgb(255, 255, 255)
        );
        assert_eq!(
            super::readable_on(Color::Rgb(255, 235, 59)),
            Color::Rgb(0, 0, 0)
        );
    }
    use super::*;
    #[test]
    fn focusing_a_docked_link_never_scrolls_and_the_page_above_keeps_clear_of_the_dock() {
        let lines: Vec<String> = (0..100).map(|n| format!("row {n}")).collect();
        let mut page = Page {
            lines,
            ..Default::default()
        };
        page.dock = Some(99);
        assert_eq!(
            focus_scroll(&page, 10, 99, 0, 24),
            10,
            "the dock is always on screen"
        );
        // A link on the row just above the dock is scrolled to clear it: 23 rows are free.
        let free = focus_scroll(&page, 0, 23, 0, 24);
        assert!(
            free >= 1,
            "row 23 sits under the dock without scrolling: {free}"
        );
        assert_eq!(focus_scroll(&page, 0, 5, 0, 24), 0);
        page.dock = None;
        assert_eq!(
            focus_scroll(&page, 0, 23, 0, 24),
            0,
            "without a dock row 23 fits"
        );
    }
    #[test]
    fn link_focus_scroll_preserves_visible_context_and_moves_only_past_viewport_edges() {
        assert_eq!(link_scroll(0, 7, 24, 10), 0, "short page stays at top");
        assert_eq!(
            link_scroll(10, 15, 24, 100),
            10,
            "visible link retains context"
        );
        assert_eq!(
            link_scroll(10, 9, 24, 100),
            9,
            "previous link enters at top"
        );
        assert_eq!(
            link_scroll(10, 34, 24, 100),
            11,
            "next link enters at bottom"
        );
        assert_eq!(
            link_scroll(76, 0, 24, 100),
            0,
            "wrapped focus returns to top"
        );
        assert_eq!(
            link_scroll(100, 9, 24, 10),
            0,
            "shrunk page clamps old scroll"
        );
        assert_eq!(link_scroll(0, 99, 24, 100), 76, "last page stays filled");
        assert_eq!(link_scroll(u16::MAX, usize::MAX, 0, 0), 0);
        assert_eq!(link_scroll(0, usize::MAX, 1, usize::MAX), u16::MAX);
    }
    #[test]
    fn native_notices_replace_website_colors_and_wrap_within_the_panel() {
        use ratatui::{buffer::Buffer, layout::Rect};
        for (base, fg, bg) in [
            (Style::default(), Color::Reset, Color::Reset),
            (
                Style::default().fg(Color::White).bg(Color::Black),
                Color::White,
                Color::Black,
            ),
            (
                Style::default().fg(Color::Black).bg(Color::White),
                Color::Black,
                Color::White,
            ),
        ] {
            let outside = Rect::new(0, 0, 32, 9);
            let area = Rect::new(2, 1, 22, 6);
            let mut buffer = Buffer::empty(outside);
            buffer.set_style(outside, Style::default().fg(Color::White).bg(Color::White));
            buffer[(2, 1)].set_symbol("x");
            NativeNotice {
                text: "No visible page content.\nF8 shows diagnostics.",
                base,
                scroll: 0,
            }
            .render(area, &mut buffer);
            for y in area.y..area.bottom() {
                for x in area.x..area.right() {
                    assert_eq!((buffer[(x, y)].fg, buffer[(x, y)].bg), (fg, bg));
                }
            }
            let text = (area.y..area.bottom())
                .map(|y| {
                    (area.x..area.right())
                        .map(|x| buffer[(x, y)].symbol())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join(" ");
            assert!(
                text.contains("No visible page") && text.contains("F8 shows diagnostics."),
                "{text}"
            );
            assert_eq!(
                (buffer[(0, 0)].fg, buffer[(0, 0)].bg),
                (Color::White, Color::White)
            );
        }
    }
    #[test]
    fn empty_notice_prioritizes_the_resource_failure_without_claiming_site_support() {
        let mut page = message("");
        page.warnings = vec![
            "External script unavailable or blocked".into(),
            "Subresource unavailable (script): Resource exceeds byte limit".into(),
        ];
        let text = empty_page_notice(&page);
        assert!(text.contains("Resource exceeds byte limit") && text.contains("F8"));
    }
    #[test]
    fn empty_notice_recommends_expanded_only_for_standard_byte_failures() {
        for (failure, mode, hint) in [
            ("Resource exceeds byte limit", "standard", true),
            ("Decoded resource exceeds byte limit", "standard", true),
            ("Resource exceeds byte limit", "expanded", false),
            ("Request timed out", "standard", false),
        ] {
            let mut page = message("");
            page.warnings = vec![format!(
                "Subresource unavailable (script): {failure} (mode: {mode})"
            )];
            let text = empty_page_notice(&page);
            assert_eq!(text.contains("metis --resource-mode expanded"), hint);
            assert!(text.contains("may require web APIs"));
        }
    }
    #[test]
    fn stale_response_cannot_replace_new_navigation() {
        let mut t = Tab::home(1, "test");
        t.navigate("https://one.test".into(), true);
        let old = t.generation;
        t.navigate("https://two.test".into(), true);
        assert!(!t.accept(old, Ok(message("stale"))));
        assert!(t.loading);
        assert!(!t.page.text().contains("stale"));
        assert!(t.accept(t.generation, Ok(message("new"))));
        assert!(!t.loading);
        assert_eq!(t.page.text(), "new");
    }
    #[test]
    fn new_navigation_truncates_forward_history() {
        let mut t = Tab::home(1, "test");
        for url in ["one", "two", "three"] {
            t.navigate(url.into(), true);
        }
        t.position = 0;
        t.navigate("four".into(), true);
        assert_eq!(t.history, vec!["one", "four"]);
    }
    #[test]
    fn find_wraps_and_handles_missing_text() {
        let mut t = Tab::home(1, "test");
        t.page = message("Alpha\nbeta\nALPHA");
        let mut status = String::new();
        find(&mut t, "alpha", true, &mut status);
        assert_eq!(t.scroll, 2);
        find(&mut t, "alpha", true, &mut status);
        assert_eq!(t.scroll, 0);
        find(&mut t, "missing", true, &mut status);
        assert!(status.contains("No match"));
    }
}
