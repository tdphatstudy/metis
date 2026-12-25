//! Pictures and players inside a page: which ones to load, and drawing them in the cells the
//! layout kept free for them.
use super::draw::Paint;
use super::*;
use crate::network::pictures::{Delivery, Outcome, Wanted};
use metis_engine::media::Frame as Sample;
use ratatui::{
    buffer::{Buffer, Cell},
    layout::Rect,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    time::Instant,
};

/// Pictures asked for at once; the next ones follow when these are here.
const BATCH: usize = 24;
/// Decoded samples retained across all tabs.
const KEPT_BYTES: usize = 24 * 1024 * 1024;
/// How long to collect sizes before the page is laid out again for them.
const GATHER: Duration = Duration::from_millis(400);
/// The box a picture of unknown size is decoded for.
const UNKNOWN: (usize, usize) = (40, 12);
/// Sixel pictures cannot be moved, so while the page moves they are drawn in half blocks.
const REST: Duration = Duration::from_millis(200);

type Look = ((u16, u16), crate::terminal::Depth, bool, [u8; 3]);
struct Drawn {
    sample: Sample,
    /// Stands for the content.
    key: u64,
    cells: RefCell<Option<(Look, Buffer)>>,
}
enum State {
    Waiting,
    Failed,
    Ready(Box<Drawn>),
}
struct Entry {
    size: (usize, usize),
    state: State,
}
/// The pictures of one document.
#[derive(Default)]
pub(super) struct Gallery {
    entries: HashMap<String, Entry>,
    /// What the layout knows already.
    told: HashSet<String>,
    sizes: Vec<(String, u32, u32)>,
    since: Option<Instant>,
    /// The next page has the new sizes in it.
    pub(super) resized: bool,
}
impl Gallery {
    pub(super) fn waiting(&self) -> bool {
        !self.sizes.is_empty()
            || self
                .entries
                .values()
                .any(|entry| matches!(entry.state, State::Waiting))
    }
    /// The renderer started over and has no sizes any more.
    pub(super) fn retell(&mut self) {
        self.told.clear();
    }
    /// What should be asked for now, given the document rows in and near view.
    fn wanted(
        &mut self,
        page: &Page,
        near: &[std::ops::Range<usize>],
    ) -> Vec<(String, usize, usize)> {
        let mut list: Vec<(String, usize, usize)> = Vec::new();
        for image in page.images.iter().filter(|image| {
            near.iter()
                .any(|rows| image.line < rows.end && image.line + image.height.max(1) > rows.start)
        }) {
            if image.width == 0 && !image.ask
                || !legible(image, crate::graphics::protocol().is_some())
            {
                continue;
            }
            let (columns, rows) = if image.width == 0 {
                UNKNOWN
            } else {
                (image.width, image.height)
            };
            let stale = match self.entries.get(&image.target) {
                None => true,
                Some(Entry {
                    state: State::Ready(drawn),
                    size,
                }) => {
                    // The box grew: a sharper sample exists only if the file has more pixels.
                    let (now, before) = (
                        crate::graphics::canvas(columns, rows),
                        crate::graphics::canvas(size.0, size.1),
                    );
                    columns * 4 > size.0 * 5
                        && now.0 > before.0
                        && drawn.sample.original_width > drawn.sample.width
                }
                Some(_) => false,
            };
            if !stale {
                self.know(image);
                continue;
            }
            let room = list.len() < BATCH;
            match list.iter_mut().find(|(source, ..)| *source == image.target) {
                Some(same) => (same.1, same.2) = (same.1.max(columns), same.2.max(rows)),
                None if room => list.push((image.target.clone(), columns, rows)),
                None => {}
            }
        }
        list
    }
    /// Pass on a size the layout is missing, or that there is nothing to leave room for.
    fn know(&mut self, image: &crate::engine::Image) {
        let size = match self.entries.get(&image.target).map(|entry| &entry.state) {
            Some(State::Failed) => (0, 0),
            Some(State::Ready(drawn)) if image.ask => {
                (drawn.sample.original_width, drawn.sample.original_height)
            }
            _ => return,
        };
        if self.told.len() < 400 && self.told.insert(image.target.clone()) {
            self.sizes.push((image.target.clone(), size.0, size.1));
            self.since.get_or_insert_with(Instant::now);
        }
    }
    pub(super) fn arrive(&mut self, delivery: Delivery) {
        let Delivery {
            wanted, outcome, ..
        } = delivery;
        let state = match outcome {
            Outcome::Later => {
                self.entries.remove(&wanted.source);
                return;
            }
            Outcome::Failed => State::Failed,
            Outcome::Ready(sample) => {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::hash::DefaultHasher::new();
                (sample.width, sample.height, &sample.rgba).hash(&mut hasher);
                State::Ready(Box::new(Drawn {
                    sample,
                    key: hasher.finish(),
                    cells: RefCell::default(),
                }))
            }
        };
        self.entries.insert(
            wanted.source,
            Entry {
                size: (wanted.columns, wanted.rows),
                state,
            },
        );
    }
    fn ready(&self, source: &str) -> Option<&Drawn> {
        match &self.entries.get(source)?.state {
            State::Ready(drawn) => Some(drawn),
            _ => None,
        }
    }
    fn decoded_bytes(&self) -> usize {
        self.entries
            .values()
            .map(|entry| match &entry.state {
                State::Ready(drawn) => drawn.sample.rgba.len(),
                _ => 0,
            })
            .sum()
    }

    fn drop_samples(&mut self) {
        self.entries
            .retain(|_, entry| !matches!(entry.state, State::Ready(_)));
    }
}

/// A logo that is a word, three rows high, is a smudge in half blocks: its name, which stands in
/// its place until it is drawn, says more. With real pixels it can be read.
fn legible(image: &crate::engine::Image, pixels: bool) -> bool {
    pixels
        || image.label.is_empty()
        || image.label == crate::engine::UNNAMED
        || image.height > 3
        || image.width < image.height * 5
        || !image.target.starts_with(crate::engine::DRAWING)
}

/// The player started inside a page.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Place {
    pub(super) tab: u64,
    pub(super) generation: u64,
    pub(super) video: usize,
}

impl<'a> App<'a> {
    pub(super) fn accept_picture(&mut self, mut delivery: Delivery) {
        let Some(index) = self
            .tabs
            .list
            .iter()
            .position(|tab| (tab.id, tab.generation) == delivery.key)
        else {
            return;
        };
        if let Outcome::Ready(sample) = &delivery.outcome {
            let incoming = sample.rgba.len();
            if index != self.tabs.active {
                delivery.outcome = Outcome::Later;
            } else if self
                .tabs
                .list
                .iter()
                .map(|tab| tab.gallery.decoded_bytes())
                .sum::<usize>()
                + incoming
                > KEPT_BYTES
            {
                for (other, tab) in self.tabs.list.iter_mut().enumerate() {
                    if other != index {
                        tab.gallery.drop_samples();
                    }
                }
                if self.tabs.list[index].gallery.decoded_bytes() + incoming > KEPT_BYTES {
                    delivery.outcome = Outcome::Failed;
                }
            }
        }
        self.tabs.list[index].gallery.arrive(delivery);
    }

    /// Whether this terminal has what pictures need.
    pub(super) fn shows_pictures(&self) -> bool {
        let settings = &self.config.settings;
        settings.pictures
            && !self.config.options.no_images
            && !self.config.data_saver()
            && settings.theme != crate::config::Theme::Monochrome
            && self.depth != crate::terminal::Depth::Mono
            && !settings.ascii_borders
            && !crate::chrome::ascii()
    }
    /// Ask for the pictures in and near view, and tell the layout the sizes it is missing.
    pub(super) fn load_pictures<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> Result<()> {
        if self.config.data_saver() {
            return Ok(());
        }
        let t = &mut self.tabs.list[self.tabs.active];
        if t.loading.is_some()
            || t.provisional
            || t.failed
            || t.page.images.is_empty()
            || t.page.url.is_empty()
            || t.image.is_some()
            || t.video.is_some()
        {
            return Ok(());
        }
        let size = terminal.size()?;
        let height = usize::from(size.height.saturating_sub(draw::CHROME_ROWS));
        let near: Vec<_> = t
            .viewport((size.width, height as u16))
            .regions()
            .into_iter()
            .filter(|region| region.height > 0)
            .map(|region| {
                region.start.saturating_sub(height)
                    ..region.start + usize::from(region.height) + height
            })
            .collect();
        let list = t.gallery.wanted(&t.page, &near);
        if !list.is_empty() {
            let mut wanted = Vec::new();
            for (source, columns, rows) in &list {
                match t.link_url(source) {
                    Ok(address) => wanted.push(Wanted {
                        source: source.clone(),
                        address: address.into(),
                        columns: *columns,
                        rows: *rows,
                    }),
                    Err(_) => {
                        t.gallery.entries.insert(
                            source.clone(),
                            Entry {
                                size: (*columns, *rows),
                                state: State::Failed,
                            },
                        );
                    }
                }
            }
            let sent: Vec<_> = wanted
                .iter()
                .map(|w| (w.source.clone(), (w.columns, w.rows)))
                .collect();
            let request = Request::operation(t, Task::Pictures(wanted), None);
            if !sent.is_empty() && self.net.tx.try_send(request).is_ok() {
                for (source, size) in sent {
                    let known = t.gallery.entries.remove(&source);
                    // The smaller sample stays up until the sharper one is here.
                    let state = match known {
                        Some(Entry {
                            state: State::Ready(drawn),
                            ..
                        }) => State::Ready(drawn),
                        _ => State::Waiting,
                    };
                    t.gallery.entries.insert(source, Entry { size, state });
                }
            }
        }
        let due = t.gallery.since.is_some_and(|since| {
            since.elapsed() >= GATHER
                || !t
                    .gallery
                    .entries
                    .values()
                    .any(|entry| matches!(entry.state, State::Waiting))
        });
        if due && !t.busy {
            let sizes: Vec<_> = t.gallery.sizes.iter().take(128).cloned().collect();
            let count = sizes.len();
            let command = crate::protocol::Command::Pictures {
                sizes,
                width: size.width as usize,
            };
            if send_command(&self.net.tx, t, command, None) {
                t.gallery.sizes.drain(..count);
                t.gallery.since = (!t.gallery.sizes.is_empty()).then(Instant::now);
                t.gallery.resized = true;
            }
        }
        Ok(())
    }
    /// Whether pictures with real pixels may be drawn now, or the page is still moving.
    pub(super) fn at_rest(&self) -> bool {
        crate::graphics::protocol() != Some(crate::graphics::Protocol::Sixel)
            || self.still.1.elapsed() >= REST
    }
    /// Notes that something on the page moved.
    pub(super) fn note_movement(&mut self) {
        let t = &self.tabs.list[self.tabs.active];
        let now = (
            (t.id, t.generation),
            (t.scroll, t.horizontal),
            t.popup.is_some(),
            self.mode,
            self.last_size,
        );
        if self.still.0 != now {
            self.still = (now, Instant::now());
        }
    }
    /// The player running in the page now in front.
    pub(super) fn page_player(&self) -> Option<usize> {
        let t = &self.tabs.list[self.tabs.active];
        self.preview
            .place
            .filter(|place| (place.tab, place.generation) == (t.id, t.generation))
            .map(|place| place.video)
            .filter(|video| *video < t.page.videos.len())
    }
    /// Play a video where the page has it.
    pub(super) fn play_in_page<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
        index: usize,
    ) -> Result<()> {
        if self.tabs.list[self.tabs.active].provisional {
            self.status = "Page still loading".into();
            return Ok(());
        }
        let running = self.page_player() == Some(index);
        if let Some(video) = self.preview.video.as_mut().filter(|_| running) {
            video.toggle();
            return Ok(());
        }
        let (_, _, place) = self.video_context(KeyCode::Char('p'));
        let t = &mut self.tabs.list[self.tabs.active];
        let Some(video) = t.page.videos.get(index) else {
            return Ok(());
        };
        // Without FFmpeg there is no preview, but the same key can still show the video.
        if crate::video::available().is_err() && !crate::admin::policy().no_player {
            let target = video.target.clone();
            self.status = play(terminal, &mut self.player, place, t, Some(&target))?;
            return Ok(());
        }
        let target = match t.link_url(&video.target) {
            Ok(target) => target.to_string(),
            Err(error) => {
                self.status = format!("Invalid video URL: {error}");
                return Ok(());
            }
        };
        let size = (video.width.max(16), video.height.saturating_sub(1).max(4));
        self.preview.token = self.preview.token.wrapping_add(1);
        let token = self.preview.token;
        if request_media(
            &self.net.tx,
            t,
            Task::PreviewVideo { token },
            target.clone(),
            size.0,
            size.1,
        ) {
            self.preview.place = Some(Place {
                tab: t.id,
                generation: t.generation,
                video: index,
            });
            self.preview.loading = true;
            self.preview.video = None;
            self.preview.video_url = target;
            self.status = "Loading video… · Esc stops".into();
        } else {
            self.status = "Request queue full; try again".into();
        }
        Ok(())
    }
    pub(super) fn stop_page_player(&mut self) {
        if self.preview.place.take().is_some() {
            self.preview.token = self.preview.token.wrapping_add(1);
            self.preview.loading = false;
            self.preview.video = None;
        }
    }

    /// Draw the pictures and players of the rows in `region`.
    pub(super) fn draw_pictures(
        &self,
        buffer: &mut Buffer,
        region: Rect,
        (scroll, horizontal): (usize, usize),
        canvas: Option<Color>,
        paint: &Paint,
    ) {
        let t = &self.tabs.list[self.tabs.active];
        let sharp = self.at_rest();
        let playing = self.page_player();
        let covered = |index: usize, line: usize, column: usize| {
            t.page.layers.iter().any(|layer| {
                layer.images > index
                    && (layer.line..layer.line + layer.height).contains(&line)
                    && (layer.column..layer.column + layer.width).contains(&column)
            })
        };
        let mut put = |index: usize,
                       (line, column): (usize, usize),
                       size: (usize, usize),
                       drawn: &Drawn,
                       keep: bool| {
            let corner = (
                i32::from(region.x) + column as i32 - horizontal as i32,
                i32::from(region.y) + line as i32 - scroll as i32,
            );
            let Some(visible) = clip(corner, size, region) else {
                return;
            };
            let size = (size.0 as u16, size.1 as u16);
            let backdrop = backdrop(&t.page, line, column, canvas);
            let look = (size, paint.depth, paint.ascii, backdrop);
            let mut cells = drawn.cells.borrow_mut();
            if cells.as_ref().is_none_or(|(old, _)| *old != look) {
                *cells = Some((look, half_blocks(&drawn.sample, look)));
            }
            let Some((_, cells)) = cells.as_ref() else {
                return;
            };
            let mut whole = true;
            for at in visible.positions() {
                let (x, y) = (i32::from(at.x) - corner.0, i32::from(at.y) - corner.1);
                if covered(index, line + y as usize, column + x as usize) {
                    whole = false;
                    continue;
                }
                let from = &cells[(x as u16, y as u16)];
                if *from == Cell::EMPTY {
                    // The description made way for the picture.
                    buffer[at].set_symbol(" ");
                } else {
                    buffer[at] = from.clone();
                }
            }
            if whole && sharp && !paint.ascii && paint.depth != crate::terminal::Depth::Mono {
                let [r, g, b] = backdrop.map(u64::from);
                let picture = crate::graphics::Picture::in_page(
                    &drawn.sample,
                    drawn
                        .key
                        .wrapping_add((r << 16 | g << 8 | b).wrapping_mul(0x9e37_79b9_7f4a_7c15)),
                    (corner, size),
                    visible,
                    buffer,
                    backdrop,
                    keep,
                );
                paint.pictures.borrow_mut().extend(picture);
            }
        };
        for (index, image) in t.page.images.iter().enumerate() {
            if image.width == 0
                || image.line >= scroll + usize::from(region.height)
                || image.line + image.height <= scroll
            {
                continue;
            }
            let poster = playing.is_some_and(|video| {
                let video = &t.page.videos[video];
                self.preview.video.is_some()
                    && (video.line, video.column) == (image.line, image.column)
            });
            if let Some(drawn) = t.gallery.ready(&image.target).filter(|_| !poster) {
                put(
                    index,
                    (image.line, image.column),
                    (image.width, image.height),
                    drawn,
                    true,
                );
            }
        }
        let clip_of = self.preview.video.as_ref().zip(playing);
        if let Some((clip, video)) = clip_of {
            let video = &t.page.videos[video];
            if video.height > 1 {
                use std::hash::{Hash, Hasher};
                let sample = clip.frame();
                let mut hasher = std::hash::DefaultHasher::new();
                (sample.width, sample.height, &sample.rgba).hash(&mut hasher);
                let drawn = Drawn {
                    sample,
                    key: hasher.finish(),
                    cells: RefCell::default(),
                };
                put(
                    t.page.images.len(),
                    (video.line, video.column),
                    (video.width, video.height - 1),
                    &drawn,
                    false,
                );
            }
        }
        // The controls under each player.
        let mut last = None;
        for (index, video) in t.page.videos.iter().enumerate() {
            let place = (video.line, video.column);
            // Several files of one player share a box.
            if video.width == 0 || last.replace(place) == Some(place) {
                continue;
            }
            let row = video.line + video.height - 1;
            if row < scroll || row >= scroll + usize::from(region.height) {
                continue;
            }
            let running = playing.filter(|playing| {
                let other = &t.page.videos[*playing];
                (other.line, other.column) == place
            });
            let text = match (&self.preview.video, running) {
                (Some(clip), Some(_)) => format!(
                    " {} {:.0}/{:.0}s · Space · ←→ · Esc",
                    if clip.playing() { "▶" } else { "⏸" },
                    clip.time().as_secs_f64(),
                    clip.clip.duration().as_secs_f64()
                ),
                (None, Some(_)) => format!(" {} Loading…", paint.spinner),
                _ => {
                    let link = t
                        .page
                        .links
                        .iter()
                        .position(|link| link.video == Some(index));
                    match link {
                        Some(link) => format!(" ▶ [{}] {}", link + 1, video.label),
                        None => format!(" ▶ {}", video.label),
                    }
                }
            };
            let corner = (
                i32::from(region.x) + video.column as i32 - horizontal as i32,
                i32::from(region.y) + (row - scroll) as i32,
            );
            if let Some(bar) = clip(corner, (video.width, 1), region) {
                let style = Style::default().add_modifier(Modifier::REVERSED);
                buffer.set_style(bar, Style::reset().patch(style));
                for at in bar.positions() {
                    buffer[at].set_symbol(" ");
                }
                buffer.set_stringn(bar.x, bar.y, clean(&text), usize::from(bar.width), style);
            }
        }
    }
}

/// The part of a box that lies in `region`.
fn clip(corner: (i32, i32), size: (usize, usize), region: Rect) -> Option<Rect> {
    let x0 = corner.0.max(region.x.into());
    let y0 = corner.1.max(region.y.into());
    let x1 = (corner.0 + size.0 as i32).min(region.right().into());
    let y1 = (corner.1 + size.1 as i32).min(region.bottom().into());
    (x1 > x0 && y1 > y0)
        .then(|| Rect::new(x0 as u16, y0 as u16, (x1 - x0) as u16, (y1 - y0) as u16))
}
/// The colour behind a picture, for the parts of it that let it through. Where the page has
/// none, it was made for the white of other browsers.
fn backdrop(page: &Page, line: usize, column: usize, canvas: Option<Color>) -> [u8; 3] {
    let own = page
        .backgrounds
        .iter()
        .rev()
        .find(|paint| {
            (paint.line..paint.line + paint.height).contains(&line)
                && (paint.column..paint.column + paint.width).contains(&column)
        })
        .and_then(|paint| metis_engine::colors::rgb(&paint.color))
        .map(|(r, g, b)| [r, g, b]);
    own.or(match canvas {
        Some(Color::Rgb(r, g, b)) => Some([r, g, b]),
        _ => None,
    })
    .unwrap_or([255; 3])
}
fn half_blocks(sample: &Sample, (size, depth, ascii, backdrop): Look) -> Buffer {
    use ratatui::widgets::Widget;
    let area = Rect::new(0, 0, size.0, size.1);
    let mut buffer = Buffer::empty(area);
    crate::media_view::Image {
        blocks: crate::graphics::blocks(),
        frame: sample,
        depth,
        ascii,
        background: Some(backdrop),
    }
    .render(area, &mut buffer);
    buffer
}
/// The picture under a click.
pub(super) fn image_at(page: &Page, line: usize, column: usize) -> Option<usize> {
    page.images.iter().rposition(|image| {
        image.width > 0
            && (image.line..image.line + image.height).contains(&line)
            && (image.column..image.column + image.width).contains(&column)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Image;

    fn image(target: &str, line: usize, width: usize, ask: bool) -> Image {
        Image {
            target: target.into(),
            label: String::new(),
            line,
            column: 0,
            width,
            height: if width > 0 { 3 } else { 0 },
            ask,
        }
    }
    fn delivery(source: &str, outcome: Outcome) -> Delivery {
        Delivery {
            key: (1, 1),
            wanted: Wanted {
                source: source.into(),
                address: source.into(),
                columns: 6,
                rows: 3,
            },
            outcome,
        }
    }
    fn sample() -> Sample {
        Sample {
            original_width: 90,
            original_height: 40,
            width: 2,
            height: 2,
            rgba: vec![255; 16],
        }
    }
    #[test]
    fn a_small_logo_that_is_a_word_keeps_its_name_unless_it_has_real_pixels() {
        let logo = |label: &str, width: usize, height: usize, start: &str| Image {
            label: label.into(),
            height,
            ..image(&format!("{start}<svg/>"), 0, width, false)
        };
        let drawing = crate::engine::DRAWING;
        let word = logo("Acme", 15, 3, drawing);
        assert!(!legible(&word, false) && legible(&word, true));
        for other in [
            logo("Acme", 14, 3, drawing),
            logo("Acme", 40, 4, drawing),
            logo("", 15, 3, drawing),
            logo(crate::engine::UNNAMED, 15, 3, drawing),
            logo("Acme", 15, 3, "https://a.example/"),
        ] {
            assert!(legible(&other, false), "{other:?}");
        }
    }

    #[test]
    fn only_pictures_near_view_that_have_room_are_asked_for_once() {
        let page = Page {
            images: vec![
                image("logo", 2, 6, false),
                image("logo", 9, 8, false),
                image("pixel", 3, 0, false),
                image("unknown", 4, 0, true),
                image("far", 900, 6, false),
            ],
            ..Default::default()
        };
        let mut gallery = Gallery::default();
        let near = [0..60, 0..0];
        let wanted = gallery.wanted(&page, &near);
        assert_eq!(
            wanted,
            [
                ("logo".to_string(), 8, 3),
                ("unknown".to_string(), UNKNOWN.0, UNKNOWN.1)
            ]
        );
        gallery.arrive(delivery("logo", Outcome::Ready(sample())));
        let mut large = delivery("unknown", Outcome::Ready(sample()));
        (large.wanted.columns, large.wanted.rows) = UNKNOWN;
        gallery.arrive(large);
        assert!(gallery
            .wanted(&page, &near)
            .iter()
            .all(|w| w.0 != "unknown"));
        // Only the size nobody declared goes to the layout, and only once.
        assert_eq!(gallery.sizes, [("unknown".to_string(), 90, 40)]);
        gallery.sizes.clear();
        gallery.wanted(&page, &near);
        assert!(gallery.sizes.is_empty());
    }
    #[test]
    fn a_failed_picture_gives_its_room_back_and_a_dropped_one_is_asked_for_again() {
        let page = Page {
            images: vec![image("logo", 2, 6, false)],
            ..Default::default()
        };
        let mut gallery = Gallery::default();
        gallery.arrive(delivery("logo", Outcome::Failed));
        assert!(gallery.wanted(&page, &[0..9, 0..0]).is_empty());
        assert_eq!(gallery.sizes, [("logo".to_string(), 0, 0)]);
        gallery.arrive(delivery("logo", Outcome::Later));
        assert_eq!(gallery.wanted(&page, &[0..9, 0..0]).len(), 1);
    }
    #[test]
    fn boxes_are_clipped_to_the_visible_rows() {
        let region = Rect::new(0, 2, 40, 10);
        assert_eq!(clip((5, -1), (6, 5), region), Some(Rect::new(5, 2, 6, 2)));
        assert_eq!(
            clip((38, 11), (6, 5), region),
            Some(Rect::new(38, 11, 2, 1))
        );
        assert_eq!(clip((5, 12), (6, 5), region), None);
        assert_eq!(clip((-9, 3), (6, 5), region), None);
    }
}
