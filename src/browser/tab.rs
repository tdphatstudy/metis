use super::*;

#[derive(Default)]
pub(super) struct Tab {
    pub(super) id: u64,
    pub(super) generation: u64,
    pub(super) url: String,
    pub(super) page: Page,
    pub(super) image: Option<metis_engine::media::Frame>,
    pub(super) video: Option<crate::video::Playback>,
    pub(super) scroll: u16,
    /// The row at the top that the scripts of the page were last told of.
    pub(super) told_row: Option<usize>,
    /// A window of the page is open; `scroll` is the window's, this is the page's.
    pub(super) popup: Option<u16>,
    /// The one the reader closed here, by its first line.
    pub(super) dismissed: Option<String>,
    pub(super) gallery: pictures::Gallery,
    pub(super) horizontal: u16,
    pub(super) content_width: Option<usize>,
    pub(super) search: Search,
    pub(super) heading: Option<usize>,
    /// The full page's scroll, column and link while the reader view is shown.
    pub(super) full_view: Option<(u16, u16, usize)>,
    pub(super) link: usize,
    pub(super) history: Vec<String>,
    pub(super) post_entries: std::collections::BTreeSet<usize>,
    pub(super) post_auth_challenge: bool,
    pub(super) position: usize,
    pub(super) loading: Option<loader::Progress>,
    /// The page shown was rendered before its scripts ran: it can be read, not acted on.
    pub(super) provisional: bool,
    /// Keys or the mouse were used on the preview: the finished page keeps the place.
    pub(super) preview_read: bool,
    /// A page left before its load finished, still to be written into history.
    pub(super) unrecorded: Option<(String, String)>,
    /// Restored from the last session and loaded when first shown.
    pub(super) asleep: bool,
    /// The page is Metis's notice that the address could not be loaded.
    pub(super) failed: bool,
    pub(super) document_budget: Option<(crate::limits::ResourceMode, usize)>,
    pub(super) busy: bool,
    pub(super) outstanding: usize,
    pub(super) reflow: Option<usize>,
    pub(super) editor: crate::forms::Editor,
    pub(super) control: Option<control::Control>,
    pub(super) resume_edit: Option<Mode>,
    pub(super) dirty_fields: std::collections::BTreeMap<usize, crate::protocol::FieldUpdate>,
    pub(super) deferred: Option<After>,
    pub(super) before_navigation: Option<Navigation>,
    /// Where each page of this tab was scrolled to when it was left, by address.
    pub(super) left_at: std::collections::HashMap<String, Place>,
    /// Where to return to when the page being loaded finishes (back, forward and reload).
    pub(super) restore: Option<Place>,
    /// A script changed the address and is still building what belongs there.
    pub(super) route: Option<Route>,
}
/// The place a page built by its scripts opens at. It holds until the reader acts or the
/// page has had time to arrive, because its rows come a few at a time.
#[derive(Clone, Copy)]
pub(super) struct Route {
    row: u16,
    /// Where the page before it was, for a window that opens over that page.
    left: u16,
    since: std::time::Instant,
}
const ROUTE_SETTLES: std::time::Duration = std::time::Duration::from_secs(5);
/// What an address shows, as far as an application routes by it. A query or a place on the
/// page changes a part of what is there.
fn route_of(address: &str) -> Option<(String, String)> {
    let url = url::Url::parse(address).ok()?;
    let hash = url.fragment().filter(|hash| {
        let hash = hash.strip_prefix('!').unwrap_or(hash);
        hash.starts_with('/')
    });
    Some((url.path().to_owned(), hash.unwrap_or_default().to_owned()))
}
/// A reading position. `full_view` is set when the page was left in reader view,
/// where `row` counts reader rows.
#[derive(Clone, Copy, Default)]
pub(super) struct Place {
    pub(super) row: u16,
    pub(super) full_view: Option<(u16, u16, usize)>,
}
pub(super) struct Navigation {
    pub(super) url: String,
    pub(super) history: Vec<String>,
    post_entries: std::collections::BTreeSet<usize>,
    post_auth_challenge: bool,
    pub(super) position: usize,
    provisional: bool,
}
impl Tab {
    pub(super) fn home(id: u64, profile: &str) -> Self {
        Self {
            id,
            page: crate::chrome::home(profile, &[]),
            ..Self::default()
        }
    }
    pub(super) fn set_page(&mut self, page: Page) {
        self.provisional = false;
        if page.url != self.page.url || page.headings != self.page.headings {
            self.heading = None;
        }
        if std::mem::take(&mut self.gallery.resized) && self.popup.is_none() {
            self.keep_place(&page);
        }
        self.route = self
            .route
            .filter(|route| route.since.elapsed() < ROUTE_SETTLES);
        let had = self.popup.is_some();
        self.page = page;
        self.content_width = None;
        let name = self.popup_name();
        if name.is_none() {
            self.dismissed = None;
        }
        let open = name.is_some() && name != self.dismissed;
        if open && !had {
            let under = std::mem::take(&mut self.scroll);
            self.popup = Some(self.route.take().map_or(under, |route| route.left));
            let inside = self.page.links.iter().position(|link| {
                (self.page.popup.as_ref())
                    .is_some_and(|p| (p.line..p.line + p.height).contains(&link.line))
            });
            self.link = inside.unwrap_or(self.link);
        } else if had && !open {
            self.close_popup();
        }
        if let (Some(route), None) = (self.route, self.popup) {
            let last = self.page.lines.len().saturating_sub(1);
            self.scroll = route.row.min(last.min(usize::from(u16::MAX)) as u16);
            self.link = first_link_from(&self.page, self.scroll.into()).unwrap_or(0);
        }
    }
    /// Pictures above got their room: stay with the text that was at the top.
    fn keep_place(&mut self, page: &Page) {
        let top = usize::from(self.scroll);
        if top == 0 || page.images.len() != self.page.images.len() {
            return;
        }
        let pair = self.page.images.iter().zip(&page.images);
        let moved = match pair.clone().find(|(old, _)| old.line >= top) {
            Some((old, new)) => new.line as isize - old.line as isize,
            None => page.lines.len() as isize - self.page.lines.len() as isize,
        };
        self.scroll = view::scrolled(self.scroll, moved, page.lines.len());
    }
    fn popup_name(&self) -> Option<String> {
        let popup = self.page.popup.as_ref()?;
        self.page
            .lines
            .get(popup.line..popup.line + popup.height)?
            .iter()
            .map(|line| line.trim())
            .find(|line| !line.is_empty())
            .map(|line| line.chars().take(80).collect())
    }
    pub(super) fn close_popup(&mut self) {
        if let Some(scroll) = self.popup.take() {
            self.scroll = scroll;
        }
    }
    /// Put an open window away without telling the page. Its text stays after the page's.
    pub(super) fn dismiss_popup(&mut self) {
        self.dismissed = self.popup_name();
        self.close_popup();
        let row = usize::from(self.scroll);
        self.link = first_link_from(&self.page, row).unwrap_or(0);
    }
    pub(super) fn viewport(&self, (width, height): (u16, u16)) -> Viewport {
        match self.popup {
            Some(left_at) => Viewport::over(&self.page, (width, height), self.scroll, left_at),
            None => Viewport::new(&self.page, height, self.scroll),
        }
    }
    pub(super) fn clamp_horizontal(&mut self, width: u16) {
        if self.horizontal == 0 {
            return;
        }
        let cells = self.content_width.get_or_insert_with(|| {
            self.page
                .lines
                .iter()
                .map(|line| unicode_width::UnicodeWidthStr::width(line.as_str()))
                .max()
                .unwrap_or(0)
        });
        self.horizontal =
            usize::from(self.horizontal).min(cells.saturating_sub(width.into())) as u16;
    }
    pub(super) fn link_url(&self, target: &str) -> Result<url::Url, url::ParseError> {
        let base = if self.page.base_url.is_empty() {
            &self.url
        } else {
            &self.page.base_url
        };
        if base.is_empty() {
            // Built-in bookmarks contain absolute addresses and have no web origin.
            url::Url::parse(target)
        } else {
            url::Url::parse(base)?.join(target)
        }
    }
    pub(super) fn remember_position(&mut self) {
        if !self.url.is_empty() {
            if self.left_at.len() >= 64 {
                self.left_at.clear();
            }
            let place = Place {
                row: self.popup.unwrap_or(self.scroll),
                full_view: self.page.reader.then(|| self.full_view.unwrap_or_default()),
            };
            self.left_at.insert(self.url.clone(), place);
        }
    }
    /// Whether a back, forward or reload to `url` should render the reader view.
    pub(super) fn wants_reader(&self, url: &str, history_index: Option<usize>) -> bool {
        if history_index.is_none() {
            return false;
        }
        if url == self.url && self.loading.is_none() {
            return self.page.reader;
        }
        self.left_at
            .get(url)
            .is_some_and(|place| place.full_view.is_some())
    }
    pub(super) fn posted_at(&self, position: usize) -> bool {
        self.post_entries.contains(&position)
    }
    pub(super) fn set_post_document(&mut self, post: bool) {
        if post && self.position < self.history.len() {
            self.post_entries.insert(self.position);
        } else {
            self.post_entries.remove(&self.position);
        }
    }
    /// Recover the tab or history slot without sending a request to the old form action.
    pub(super) fn show_post_result_unavailable(&mut self, position: usize) {
        let address = self.history[position].clone();
        self.navigate(address, Some(position), loader::Progress::new());
        self.accept(
            self.generation,
            Ok(message("Form result unavailable · Ctrl+L opens an address")),
        );
        self.document_budget = None;
        self.set_post_document(true);
    }
    pub(super) fn saved_address(&self) -> Option<(String, bool)> {
        let address = if self.url.is_empty() {
            self.history.get(self.position)?
        } else {
            &self.url
        };
        Some((address.clone(), self.posted_at(self.position)))
    }
    pub(super) fn rollback_navigation(&mut self) {
        if let Some(previous) = self.before_navigation.take() {
            self.url = previous.url;
            self.history = previous.history;
            self.post_entries = previous.post_entries;
            self.post_auth_challenge = previous.post_auth_challenge;
            self.position = previous.position;
            self.provisional = previous.provisional;
        }
    }
    pub(super) fn show_builtin(&mut self, page: Page) {
        self.abandon_load();
        self.rollback_navigation();
        self.remember_position();
        *self = Self {
            unrecorded: self.unrecorded.take(),
            id: self.id,
            generation: self.generation + 1,
            page,
            position: self.position,
            history: std::mem::take(&mut self.history),
            post_entries: std::mem::take(&mut self.post_entries),
            left_at: std::mem::take(&mut self.left_at),
            ..Self::default()
        };
    }
    /// Apply the broker's accepted sequence in order. A history traversal
    /// reuses an existing position even when two entries have the same URL.
    pub(super) fn commit(&mut self, commit: &crate::protocol::NavigationCommit) {
        use crate::protocol::NavigationKind;
        let posted = self.posted_at(self.position);
        let routed = commit.same_document
            && matches!(
                commit.kind,
                NavigationKind::PushState
                    | NavigationKind::Assign
                    | NavigationKind::TraverseState { .. }
            )
            && route_of(&commit.url) != route_of(&self.url);
        if routed {
            self.remember_position();
        }
        if let NavigationKind::TraverseState { delta } = commit.kind {
            if let Some(position) = self
                .position
                .checked_add_signed(isize::from(delta))
                .filter(|&i| self.history.get(i) == Some(&commit.url))
            {
                self.position = position;
            }
        }
        if commit.kind == NavigationKind::PushState
            || (commit.kind == NavigationKind::Assign && commit.url != self.url)
        {
            self.history.truncate(self.position + 1);
            self.post_entries.retain(|&index| index <= self.position);
            self.history.push(commit.url.clone());
            self.position = self.history.len() - 1;
            self.set_post_document(posted && commit.same_document);
        } else if let Some(entry) = self.history.get_mut(self.position) {
            *entry = commit.url.clone();
        }
        self.url = commit.url.clone();
        if routed {
            let left = self.popup.unwrap_or(self.scroll);
            let row = match commit.kind {
                NavigationKind::TraverseState { .. } => {
                    self.left_at.get(&self.url).map_or(0, |place| place.row)
                }
                _ => 0,
            };
            self.route = Some(Route {
                row,
                left,
                since: std::time::Instant::now(),
            });
            if self.popup.is_none() {
                self.scroll = row;
            }
        }
        if !commit.same_document {
            self.route = None;
            self.popup = None;
            self.dismissed = None;
            self.search.reset_cursor();
            self.scroll = 0;
            self.told_row = None;
            self.horizontal = 0;
            self.link = 0;
            self.dirty_fields.clear();
        }
    }
    pub(super) fn navigate(
        &mut self,
        url: String,
        history_index: Option<usize>,
        progress: loader::Progress,
    ) {
        self.abandon_load();
        let preview = self.provisional;
        if preview && self.loading.is_some() {
            // A page that was read while arriving counts as visited: a download or a
            // failure that follows returns to it, not to the page before it.
            self.before_navigation = None;
            self.unrecorded = Some((self.url.clone(), self.page.title.clone()));
        }
        self.provisional = false;
        if self.before_navigation.is_none() {
            self.remember_position();
            self.before_navigation = Some(Navigation {
                url: self.url.clone(),
                history: self.history.clone(),
                post_entries: self.post_entries.clone(),
                post_auth_challenge: self.post_auth_challenge,
                position: self.position,
                provisional: preview,
            });
        }
        // Back, forward and reload restore the last reading position. A fresh
        // navigation starts at the top even when the address is unchanged.
        self.restore = if let Some(index) = history_index {
            self.position = index;
            self.left_at.get(&url).copied()
        } else {
            if !self.history.is_empty() {
                self.history.truncate(self.position + 1);
                self.post_entries.retain(|&index| index <= self.position);
            }
            self.history.push(url.clone());
            self.position = self.history.len() - 1;
            self.left_at.remove(&url);
            None
        };
        self.post_auth_challenge = false;
        self.route = None;
        self.url = url;
        if let Some(video) = &mut self.video {
            video.pause();
        }
        self.asleep = false;
        self.generation += 1;
        self.gallery = Default::default();
        self.loading = Some(progress);
    }
    pub(super) fn accept(
        &mut self,
        generation: u64,
        result: std::result::Result<Page, String>,
    ) -> bool {
        if self.generation != generation {
            return false;
        }
        let read = (self.provisional && self.preview_read)
            .then(|| Reading::of(&self.page, self.popup.unwrap_or(self.scroll), self.link));
        self.loading = None;
        self.before_navigation = None;
        self.full_view = None;
        self.heading = None;
        self.image = None;
        self.video = None;
        self.popup = None;
        self.dismissed = None;
        self.gallery = Default::default();
        self.search.reset_cursor();
        self.scroll = 0;
        self.told_row = None;
        self.horizontal = 0;
        self.link = 0;
        let restore = self.restore.take();
        self.place(result.as_ref().ok(), restore);
        if let (Some(read), Ok(page)) = (read, &result) {
            (self.scroll, self.link) = read.find(page);
        }
        if let Ok(page) = &result {
            self.arrive_at(page);
        }
        self.failed = result.is_err();
        self.set_page(result.unwrap_or_else(|e| message(&view::load_failure(&e))));
        true
    }
    /// Show a first rendering of the page still loading.
    pub(super) fn show_preview(&mut self, page: Page) {
        if self.loading.is_none() {
            return;
        }
        // A load repeated with a larger budget previews again: the reader stays put.
        if !self.provisional {
            self.preview_read = false;
            self.full_view = None;
            self.heading = None;
            self.image = None;
            self.video = None;
            self.popup = None;
            self.dismissed = None;
            self.gallery = Default::default();
            self.search.reset_cursor();
            self.scroll = 0;
            self.told_row = None;
            self.horizontal = 0;
            self.link = 0;
            self.place(Some(&page), self.restore);
        }
        self.arrive_at(&page);
        self.set_page(page);
        self.provisional = true;
    }
    /// The finished page never came; what was read stays on screen.
    pub(super) fn keep_preview(&mut self) {
        self.loading = None;
        self.before_navigation = None;
        self.restore = None;
        self.unrecorded = Some((self.url.clone(), self.page.title.clone()));
    }
    /// Whether a link on a preview can be followed: only an ordinary address
    /// elsewhere means the same before and after the scripts have run.
    pub(super) fn plain_link(&self, index: usize) -> bool {
        self.page.links.get(index).is_some_and(|link| {
            link.form.is_none()
                && !link.click_only
                && link.download.is_none()
                && link.video.is_none()
                && link.node_id.is_none()
                && self.link_url(&link.target).is_ok_and(|mut target| {
                    let fragment = target.fragment().is_some();
                    target.set_fragment(None);
                    crate::network::http_url(&target).is_ok()
                        && !(fragment
                            && url::Url::parse(&self.url).is_ok_and(|mut here| {
                                here.set_fragment(None);
                                here == target
                            }))
                })
        })
    }
    pub(super) fn abandon_load(&self) {
        if let Some(load) = &self.loading {
            load.abandon();
        }
    }
    /// Take the address the page actually came from.
    fn arrive_at(&mut self, page: &Page) {
        if !page.url.is_empty() {
            self.url = page.url.clone();
            if let Some(entry) = self.history.get_mut(self.position) {
                *entry = self.url.clone();
            }
        }
    }
    /// Where a page that has just arrived opens.
    fn place(&mut self, page: Option<&Page>, restore: Option<Place>) {
        let Some(page) = page else {
            return;
        };
        if let Some(place) = restore {
            // A reader row means nothing in the full layout: fall back to the full position.
            let row = match place.full_view {
                Some(full) if !page.reader => full.0,
                _ => place.row,
            };
            self.scroll = row.min(page.lines.len().saturating_sub(1).min(u16::MAX as usize) as u16);
            if page.reader {
                self.full_view = place.full_view;
            }
        } else {
            // An address that names a place on the page keeps the reader's own choice.
            let anchored = page.url.contains('#') || self.url.contains('#');
            if let Some(row) = buried_main(page).filter(|_| !anchored) {
                self.scroll = row.min(u16::MAX as usize) as u16;
                // Tab and Enter act on what is shown, not on the menus above it.
                self.link = first_link_from(page, row).unwrap_or(0);
            }
        }
    }
}
/// What the reader was looking at on a preview, to find it again on the finished page.
struct Reading {
    scroll: u16,
    /// Rows near the top of the view, with their distance below it.
    lines: Vec<(usize, String)>,
    link: Option<(String, usize)>,
}
impl Reading {
    fn of(page: &Page, scroll: u16, link: usize) -> Self {
        let lines = page
            .lines
            .iter()
            .skip(usize::from(scroll))
            .take(20)
            .enumerate()
            .map(|(offset, line)| (offset, unnumbered(line)))
            // Short rows repeat all over a page.
            .filter(|(_, text)| text.chars().count() >= 8)
            .take(5)
            .collect();
        Self {
            scroll,
            lines,
            link: page
                .links
                .get(link)
                .map(|link| (link.target.clone(), link.line)),
        }
    }
    /// The row that shows the same text, and the same link near it.
    fn find(&self, page: &Page) -> (u16, usize) {
        let old = usize::from(self.scroll);
        let top = self.lines.iter().find_map(|(offset, text)| {
            page.lines
                .iter()
                .enumerate()
                .filter(|(_, line)| unnumbered(line) == *text)
                .map(|(row, _)| row.saturating_sub(*offset))
                .min_by_key(|row| row.abs_diff(old))
        });
        // A reader who had not scrolled stays at the top, above what was added there.
        let top = if old == 0 { 0 } else { top.unwrap_or(old) }
            .min(page.lines.len().saturating_sub(1))
            .min(u16::MAX as usize);
        let link = self
            .link
            .as_ref()
            .and_then(|(target, line)| {
                let expected = (line + top).saturating_sub(old);
                page.links
                    .iter()
                    .enumerate()
                    .filter(|(_, link)| link.target == *target)
                    .min_by_key(|(_, link)| link.line.abs_diff(expected))
                    .map(|(index, _)| index)
            })
            .or_else(|| first_link_from(page, top))
            .unwrap_or(0);
        (top as u16, link)
    }
}
/// A row's text without link numbers, which shift when scripts add links.
fn unnumbered(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('[') {
        let digits = rest[start + 1..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        if digits > 0 && rest[start + 1 + digits..].starts_with(']') {
            text.push_str(&rest[..start]);
            rest = &rest[start + digits + 2..];
        } else {
            text.push_str(&rest[..=start]);
            rest = &rest[start + 1..];
        }
    }
    text.push_str(rest);
    text.trim().to_owned()
}
/// Rows of menus above the content, about two screens, that are worth skipping on their own.
const LONG_PREAMBLE: usize = 40;

/// Where to start reading when the content is buried: at the main landmark, if the menus above
/// it run for screens, or if stylesheets did not fit and the menus a site keeps closed are
/// spread out there.
pub(super) fn buried_main(page: &Page) -> Option<usize> {
    let styles_cut = styles_cut(page);
    page.main
        .filter(|&row| row < page.lines.len() && (styles_cut && row > 0 || row > LONG_PREAMBLE))
}
/// The first link on or below a row.
pub(super) fn first_link_from(page: &Page, row: usize) -> Option<usize> {
    page.links.iter().position(|link| link.line >= row)
}
pub(super) fn styles_cut(page: &Page) -> bool {
    page.warnings
        .iter()
        .any(|warning| warning.contains("(stylesheet)") && warning.contains("byte limit"))
}

pub(super) fn message(text: &str) -> Page {
    Page {
        version: 1,
        lines: clean(text).lines().map(str::to_owned).collect(),
        ..Page::default()
    }
}
