mod app;
mod bookmarks;
mod browse;
mod control;
mod draw;
mod events;
mod history_view;
pub(crate) mod keymap;
mod loader;
mod media;
mod modes;
mod paint;
mod palette;
mod pictures;
mod reading;
mod search;
mod session;
mod settings;
mod sign_in;
mod tab;
#[cfg(test)]
mod tests;
mod theme;
mod updates;
mod upload;
mod view;
mod viewport;
use crate::{
    clean,
    engine::{Link, Page},
};
use anyhow::{bail, Context, Result};
use app::{App, Ctx, Flow};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use history_view::HistoryView;
use media::{image_page, image_reply, image_reply_none, request_media};
use paint::{canvas_colors, visible_lines};
use ratatui::{
    backend::Backend,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Widget},
    Terminal,
};
use rusqlite::{params, Connection};
use search::{Search, Step};
use std::{sync::mpsc, time::Duration};
use tab::{message, Tab};
use viewport::Viewport;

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
    if let Some(why) = crate::network::diagnose::reason(page) {
        return format!("No visible page content.\nWhy: {why}.\nF8 shows page/script diagnostics · r reloads · Ctrl+L opens another address.");
    }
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
    format!("No visible page content.{reason}{capacity_hint}\nThis page may require web APIs that Metis does not support yet.\nIf it is a video page, p plays it in mpv.\nF8 shows page/script diagnostics · r reloads · Ctrl+L opens another address.")
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Browse,
    Address,
    Find,
    Settings,
    SettingValue,
    Form,
    Control,
    Hints,
    Diagnostics,
    Help,
    History,
    Downloads,
    Images,
    ImageView,
    Videos,
    VideoView,
    Palette,
    Rename,
    ImportBookmarks,
    SignIn,
    Upload,
}
/// An explicit link action bypasses the page's click listeners.
#[derive(Clone, Copy, PartialEq)]
enum LinkTab {
    Current,
    New,
}
enum Task {
    Load(loader::Progress, Option<i8>),
    PreviewImage {
        token: u64,
    },
    PreviewVideo {
        token: u64,
    },
    ResizeImage {
        preview: Option<u64>,
    },
    /// Load pictures of the page in front. Each comes back in a response of its own.
    Pictures(Vec<crate::network::pictures::Wanted>),
    Worker(crate::protocol::Command),
    Activate {
        closed: Option<u64>,
    },
    Loaded(Box<Result<crate::network::Document>>, loader::Progress),
}
/// A queued navigation owns all its context. Consuming or rejecting the target
/// must also consume its initiator, history position and any form data.
#[derive(Default)]
struct PendingNavigation {
    target: String,
    initiator: Option<String>,
    submission: Option<crate::network::Submission>,
    history_index: Option<usize>,
}
impl PendingNavigation {
    fn address(target: String) -> Self {
        Self {
            target,
            ..Self::default()
        }
    }
    fn link(target: String, source: String) -> Self {
        Self {
            initiator: (!source.is_empty()).then_some(source),
            ..Self::address(target)
        }
    }
    fn history(target: String, index: usize) -> Self {
        Self {
            history_index: Some(index),
            ..Self::address(target)
        }
    }
    fn submit(target: String, submission: crate::network::Submission) -> Self {
        Self {
            submission: Some(submission),
            ..Self::address(target)
        }
    }

    fn destination(&self, settings: &crate::config::Settings) -> Result<String> {
        if self.submission.is_some() || self.initiator.is_some() {
            // Already resolved by the document. Never turn a rejected form action
            // or a malformed link into a search or a different absolute URL.
            let url = url::Url::parse(&self.target)?;
            crate::network::http_url(&url)?;
            Ok(url.into())
        } else {
            settings.destination(&self.target)
        }
    }
}
/// The live form and button that a submission came from.
struct Submitter {
    form: usize,
    button: Option<usize>,
}
enum After {
    Reader(bool),
    Navigate(String, String),
    Download(String, String, String),
    Submit(String, crate::network::Submission, Option<Submitter>),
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
    /// Render a new document in reader view (back, forward and reload).
    reader: bool,
    /// Leave room for the pictures of a new document.
    pictures: bool,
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
            reader: false,
            pictures: false,
            initiator: None,
            submission: None,
            task,
            after,
        }
    }
}
struct Response {
    /// A first rendering of a page whose load is still running.
    provisional: bool,
    picture: Option<crate::network::pictures::Delivery>,
    resumed: bool,
    /// The page did not fit its budget; loading it again gives it the larger one.
    outgrown: bool,
    challenge: Option<crate::network::auth::Challenge>,
    document_error: Option<reqwest::StatusCode>,
    post_document: Option<bool>,
    document_budget: Option<(crate::limits::ResourceMode, usize)>,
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
impl Response {
    fn preview_of(id: u64, generation: u64, page: Page) -> Self {
        let mut reply = image_reply_none();
        reply.page = Some(page);
        Self {
            provisional: true,
            picture: None,
            resumed: false,
            outgrown: false,
            challenge: None,
            document_error: None,
            post_document: None,
            document_budget: None,
            video_preview: false,
            video: None,
            download: None,
            preview: None,
            id,
            generation,
            result: Ok(reply),
            navigation: false,
            acknowledged: Vec::new(),
            after: None,
        }
    }
    fn picture(delivery: crate::network::pictures::Delivery) -> Self {
        Self {
            id: delivery.key.0,
            generation: delivery.key.1,
            picture: Some(delivery),
            provisional: false,
            resumed: false,
            outgrown: false,
            challenge: None,
            document_error: None,
            post_document: None,
            document_budget: None,
            video_preview: false,
            video: None,
            download: None,
            preview: None,
            result: Ok(image_reply_none()),
            navigation: false,
            acknowledged: Vec::new(),
            after: None,
        }
    }
}
/// One label per tab: its number, the page title (or address) and a spinner while it loads.
fn tab_labels(tabs: &[Tab], active: usize, spinner: &str) -> Vec<String> {
    tabs.iter()
        .enumerate()
        .map(|(i, t)| {
            let ready = i != active && t.loading.as_ref().is_some_and(|load| load.fetched());
            let host = ready
                .then(|| url::Url::parse(&t.url).ok()?.host_str().map(str::to_owned))
                .flatten();
            let title = if let Some(host) = host.as_deref() {
                host
            } else if t.loading.is_some() {
                "Loading"
            } else if !t.page.title.is_empty() {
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
                match &t.loading {
                    Some(_) if ready => " (ready)",
                    Some(_) => spinner,
                    None => "",
                }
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
    size: ratatui::layout::Size,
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
            crate::protocol::Command::Resize {
                width: size.width as usize,
                rows: Some(size.height.saturating_sub(draw::CHROME_ROWS) as usize),
            },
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
    // A preview has no live document behind it.
    if tab.loading.is_some()
        || tab.provisional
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
    /// Asked to end by this signal.
    Signal(i32),
    Expanded(String),
}
pub struct Options {
    pub resource_mode: Option<crate::limits::ResourceMode>,
    pub no_images: bool,
    pub data_saver: bool,
}

pub fn run<B: Backend<Error = std::io::Error>>(
    terminal: &mut Terminal<B>,
    db: &Connection,
    place: &crate::profiles::Place,
    initial: Option<String>,
    options: Options,
) -> Result<Exit> {
    App::new(db, place, initial, options)?.run_loop(terminal)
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

/// The home screen of this profile, with its saved pages. A database that cannot be read
/// costs the list, never the screen.
fn home_page(db: &Connection, profile: &str) -> Page {
    let saved = bookmarks::saved(db).unwrap_or_default();
    crate::chrome::home(profile, &saved)
}

fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

/// Start editing the address: the tab's own address, selected, or an empty box on a blank tab.
fn open_address(input: &mut String, selected: &mut bool, caret: &mut usize, tab: &Tab) {
    *caret = 0;
    let shown = tab.url.as_str();
    if shown.is_empty() {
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
fn resolve_form(
    document: &str,
    page: &Page,
    action: &str,
) -> std::result::Result<url::Url, url::ParseError> {
    let base = if action.is_empty() || page.base_url.is_empty() {
        document
    } else {
        &page.base_url
    };
    url::Url::parse(base).and_then(|u| u.join(action))
}
