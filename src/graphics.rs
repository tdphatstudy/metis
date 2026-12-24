//! Real pixels in terminals that can show them: the Kitty graphics protocol or Sixel.
//! Pictures arrive here as decoded samples. Metis encodes them itself, so nothing a site sent
//! reaches the terminal as it was, and terminals without either protocol get coloured blocks.
use crate::{media_view::Blocks, terminal::Depth};
use metis_engine::media::{Frame, MAX_HEIGHT, MAX_PIXELS, MAX_WIDTH};
use ratatui::{buffer::Cell, layout::Rect};
use std::{
    io::Write,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Protocol {
    Kitty,
    Sixel,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Support {
    protocol: Option<Protocol>,
    /// Width and height of a character cell, when the terminal told.
    cell: Option<(u16, u16)>,
    /// What stands in for pixels.
    blocks: Blocks,
}
static SUPPORT: OnceLock<Support> = OnceLock::new();
static SCREEN: Mutex<Screen> = Mutex::new(Screen {
    shown: Vec::new(),
    held: Vec::new(),
    size: Rect::ZERO,
});

/// Character grids sample at most this many pixels.
const GRID: (u32, u32) = (240, 160);
/// Sixel has no scaling, so Metis enlarges small samples itself, up to this many pixels.
const ENLARGED_PIXELS: u32 = 640 * 360;

/// Ask the terminal once what it can show. Needs raw mode, before anything reads events.
pub fn detect() {
    SUPPORT.get_or_init(|| {
        let term = std::env::var("TERM").unwrap_or_default();
        let silent = Depth::detect() == Depth::Mono || matches!(term.as_str(), "linux" | "");
        let only = |protocol| Support {
            protocol,
            ..Support::default()
        };
        let support = match std::env::var("METIS_GRAPHICS").as_deref() {
            Ok("kitty") => only(Some(Protocol::Kitty)),
            Ok("sixel") => only(Some(Protocol::Sixel)),
            Ok("none" | "half" | "quadrants" | "sextants") => only(None),
            _ if silent => Support::default(),
            _ => ask(hinted(
                &term,
                std::env::var_os("TMUX").is_some(),
                std::env::var_os("KITTY_WINDOW_ID").is_some(),
                &std::env::var("TERM_PROGRAM").unwrap_or_default(),
            )),
        };
        // The fonts of the Linux console have half blocks only.
        let detail = std::env::var("METIS_GRAPHICS");
        Support {
            blocks: match detail.as_deref() {
                Ok("half") => Blocks::Half,
                Ok("sextants") => Blocks::Sextants,
                _ if term == "linux" => Blocks::Half,
                _ => Blocks::Quadrants,
            },
            ..support
        }
    });
}
/// Whether to ask for the Kitty protocol at all. A late answer to that question would be read
/// as typed keys, so only terminals that look able to answer it are asked.
fn hinted(term: &str, tmux: bool, window: bool, program: &str) -> bool {
    !tmux
        && !term.starts_with("tmux")
        && !term.starts_with("screen")
        && (window
            || term.contains("kitty")
            || term.contains("ghostty")
            || matches!(program, "WezTerm" | "ghostty"))
}
fn ask(kitty: bool) -> Support {
    let mut out = std::io::stdout();
    let mut question = Vec::new();
    if kitty {
        question.extend(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\");
    }
    // Cell size, then device attributes: every terminal answers the last one.
    question.extend(b"\x1b[16t\x1b[c");
    if out.write_all(&question).and_then(|()| out.flush()).is_err() {
        return Support::default();
    }
    parse(&answer(Duration::from_millis(if kitty {
        1000
    } else {
        300
    })))
}
/// What the terminal sends up to the end of its device attributes, or until the deadline.
fn answer(limit: Duration) -> Vec<u8> {
    use std::{
        io::{IsTerminal, Read},
        os::fd::{AsFd, AsRawFd},
    };
    let mut reply = Vec::new();
    // The same terminal crossterm reads from.
    let input = std::io::stdin();
    let tty = if input.is_terminal() {
        input.as_fd().try_clone_to_owned().map(std::fs::File::from)
    } else {
        std::fs::File::open("/dev/tty")
    };
    let Ok(mut tty) = tty else {
        return reply;
    };
    let end = Instant::now() + limit;
    while !complete(&reply) && reply.len() < 1024 {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let mut poll = libc::pollfd {
            fd: tty.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one initialized descriptor that stays open during the call.
        if unsafe { libc::poll(&mut poll, 1, left.as_millis() as i32 + 1) } <= 0 {
            break;
        }
        let mut byte = [0; 1];
        match tty.read(&mut byte) {
            Ok(1) => reply.push(byte[0]),
            _ => break,
        }
    }
    reply
}
fn attributes(reply: &str) -> Option<&str> {
    let rest = &reply[reply.rfind("\x1b[?")? + 3..];
    rest.strip_suffix('c')
}
fn complete(reply: &[u8]) -> bool {
    std::str::from_utf8(reply).is_ok_and(|reply| attributes(reply).is_some())
}
fn parse(reply: &[u8]) -> Support {
    let reply = String::from_utf8_lossy(reply);
    let sixel = attributes(&reply).is_some_and(|list| list.split(';').skip(1).any(|n| n == "4"));
    let cell = reply.split("\x1b[6;").nth(1).and_then(|rest| {
        let (height, width) = rest.split_once('t')?.0.split_once(';')?;
        plausible(width.parse().ok()?, height.parse().ok()?)
    });
    Support {
        protocol: if reply.contains("\x1b_Gi=31;OK") {
            Some(Protocol::Kitty)
        } else {
            sixel.then_some(Protocol::Sixel)
        },
        cell,
        ..Support::default()
    }
}
fn plausible(width: u16, height: u16) -> Option<(u16, u16)> {
    ((3..=100).contains(&width) && (5..=200).contains(&height)).then_some((width, height))
}

pub fn protocol() -> Option<Protocol> {
    SUPPORT.get()?.protocol
}
pub fn blocks() -> Blocks {
    SUPPORT.get().map_or(Blocks::Half, |support| support.blocks)
}
/// Cell size as the kernel knows it; a font change updates it.
fn measured() -> Option<(u16, u16)> {
    let size = crossterm::terminal::window_size().ok()?;
    plausible(
        size.width.checked_div(size.columns)?,
        size.height.checked_div(size.rows)?,
    )
}
fn cell() -> (u32, u32) {
    let (width, height) = measured()
        .or_else(|| SUPPORT.get()?.cell)
        // What a VT340 has, and what Windows Terminal scales Sixel from.
        .unwrap_or((10, 20));
    (width.into(), height.into())
}
/// Size to give a player that cannot find the terminal's pixel size by itself.
pub fn screen_without_pixels() -> Option<(u32, u32)> {
    if measured().is_some() {
        return None;
    }
    let (columns, rows) = crossterm::terminal::size().ok()?;
    let (width, height) = cell();
    Some((u32::from(columns) * width, u32::from(rows) * height))
}
/// Shrinks a box to an area, keeping its shape.
fn within(width: u32, height: u32, pixels: u32) -> (u32, u32) {
    let area = f64::from(width) * f64::from(height);
    let scale = (f64::from(pixels) / area).sqrt().min(1.0);
    let shrink = |side: u32| ((f64::from(side) * scale) as u32).max(1);
    (shrink(width), shrink(height))
}
/// The largest sample worth decoding for an area of the screen, in square pixels.
pub fn canvas(columns: usize, rows: usize) -> (u32, u32) {
    let (columns, rows) = (columns.clamp(1, 4096) as u32, rows.clamp(1, 4096) as u32);
    if protocol().is_none() {
        return if blocks() == Blocks::Half {
            (columns.min(GRID.0), (rows * 2).min(GRID.1))
        } else {
            ((columns * 2).min(GRID.0 * 2), (rows * 4).min(GRID.1 * 2))
        };
    }
    let (width, height) = cell();
    within(
        (columns * width).min(MAX_WIDTH),
        (rows * height).min(MAX_HEIGHT),
        MAX_PIXELS,
    )
}
/// The same for each picture of a video, of which many are kept.
pub fn video_canvas(columns: usize, rows: usize, grid: (u32, u32), pixels: u32) -> (u32, u32) {
    let (width, height) = canvas(columns, rows);
    if protocol().is_none() && blocks() == Blocks::Half {
        return (width.min(grid.0), height.min(grid.1));
    }
    within(width, height, pixels)
}

/// Where a picture is on the screen, and which one. The screen size is part of it because
/// a resize clears the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub area: Rect,
    pub screen: Rect,
    key: u64,
    /// The part of the sample inside `area` (x, y, width, height), when it is not all of it.
    crop: Option<[u32; 4]>,
    /// The terminal keeps it for when it scrolls back into view.
    keep: bool,
}
/// A picture the frame being drawn wants to show.
pub struct Picture {
    shown: Shown,
    /// Blocks drawn in its place. Whatever covers one of them hides the picture.
    cells: Vec<Cell>,
    /// Where those are.
    region: Rect,
    /// Missing when the terminal has this very picture already.
    pixels: Option<Pixels>,
}
struct Pixels {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}
/// The size in pixels, and the cells it takes, of a sample fitted into `area`.
fn fit(frame: &Frame, area: Rect, cell: (u32, u32)) -> (u32, u32, Rect) {
    let (width, height) = (
        u32::from(area.width) * cell.0,
        u32::from(area.height) * cell.1,
    );
    let scale = (f64::from(width) / f64::from(frame.width))
        .min(f64::from(height) / f64::from(frame.height));
    let wide = ((f64::from(frame.width) * scale) as u32).clamp(1, width);
    let high = ((f64::from(frame.height) * scale) as u32).clamp(1, height);
    placed(wide, high, area, cell)
}
fn placed(wide: u32, high: u32, area: Rect, cell: (u32, u32)) -> (u32, u32, Rect) {
    let columns = wide.div_ceil(cell.0) as u16;
    let rows = high.div_ceil(cell.1) as u16;
    let area = Rect::new(
        area.x + (area.width - columns.min(area.width)) / 2,
        area.y,
        columns.min(area.width),
        rows.min(area.height),
    );
    (wide, high, area)
}
impl Picture {
    /// `buffer` already holds the block version of `frame` in `area`.
    pub fn new(
        frame: &Frame,
        area: Rect,
        buffer: &ratatui::buffer::Buffer,
        background: impl Fn([u8; 4], u32, u32) -> [u8; 3],
    ) -> Option<Self> {
        use std::hash::{Hash, Hasher};
        let protocol = protocol()?;
        if area.is_empty() {
            return None;
        }
        let cell = cell();
        let (mut wide, mut high, mut place) = fit(frame, area, cell);
        if protocol == Protocol::Sixel {
            let most = ENLARGED_PIXELS.max(frame.width * frame.height);
            if wide * high > most {
                let (w, h) = within(wide, high, most);
                (wide, high, place) = placed(w, h, area, cell);
            }
        }
        let mut hasher = std::hash::DefaultHasher::new();
        (frame.width, frame.height, wide, high, &frame.rgba).hash(&mut hasher);
        let shown = Shown {
            area: place,
            screen: buffer.area,
            key: hasher.finish(),
            crop: None,
            keep: false,
        };
        let pixels = (!state().shown.contains(&shown)).then(|| {
            let pixels = Pixels::of(frame, background);
            // Kitty scales to the cells by itself.
            if protocol == Protocol::Sixel {
                pixels.resized(wide, high)
            } else {
                pixels
            }
        });
        Some(Self {
            shown,
            cells: area.positions().map(|at| buffer[at].clone()).collect(),
            region: area,
            pixels,
        })
    }
    /// The visible part of a picture in a page. `corner` is the screen cell of the top left of
    /// its box, which may be outside; `region` is what can be seen of the box, already drawn
    /// in blocks. `key` stands for the sample on this background.
    pub fn in_page(
        frame: &Frame,
        key: u64,
        (corner, size): ((i32, i32), (u16, u16)),
        region: Rect,
        buffer: &ratatui::buffer::Buffer,
        background: [u8; 3],
        keep: bool,
    ) -> Option<Self> {
        let protocol = protocol()?;
        let cell = cell();
        let (wide, high, place) = fit(frame, Rect::new(0, 0, size.0, size.1), cell);
        let left = corner.0 + i32::from(place.x);
        let top = corner.1 + i32::from(place.y);
        let (x0, y0) = (left.max(region.x.into()), top.max(region.y.into()));
        let x1 = (left + i32::from(place.width)).min(region.right().into());
        let y1 = (top + i32::from(place.height)).min(region.bottom().into());
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let area = Rect::new(x0 as u16, y0 as u16, (x1 - x0) as u16, (y1 - y0) as u16);
        // The part of the sample, or for Sixel of the enlarged one, that lies in the area.
        let (across, down) = match protocol {
            Protocol::Kitty => (frame.width, frame.height),
            Protocol::Sixel => (wide, high),
        };
        let part = |from: i32, cells: u16, of: u16, pixels: u32, side: u32| {
            let at = |cells: u32| match protocol {
                Protocol::Sixel => (cells * side).min(pixels),
                Protocol::Kitty => cells * pixels / u32::from(of),
            };
            let start = at(from as u32);
            (
                start,
                at(from as u32 + u32::from(cells)).max(start + 1) - start,
            )
        };
        let whole = (area.width, area.height) == (place.width, place.height);
        let crop = (!whole).then(|| {
            let (x, w) = part(x0 - left, area.width, place.width, across, cell.0);
            let (y, h) = part(y0 - top, area.height, place.height, down, cell.1);
            [x.min(across - 1), y.min(down - 1), w, h]
        });
        let shown = Shown {
            area,
            screen: buffer.area,
            key,
            crop,
            keep,
        };
        let has = {
            let state = state();
            state.shown.contains(&shown)
                || protocol == Protocol::Kitty && state.has(id(key), buffer.area)
        };
        let pixels = (!has).then(|| {
            let pixels = Pixels::of(frame, |pixel, _, _| {
                crate::media_view::over(pixel, background)
            });
            match (protocol, crop) {
                (Protocol::Kitty, _) => pixels,
                (_, None) => pixels.resized(wide, high),
                (_, Some(crop)) => pixels.resized(wide, high).cropped(crop),
            }
        });
        Some(Self {
            shown,
            cells: region.positions().map(|at| buffer[at].clone()).collect(),
            region,
            pixels,
        })
    }
    /// Once everything is drawn: make room for the picture, unless something lies over it.
    pub fn settle(
        self,
        buffer: &mut ratatui::buffer::Buffer,
        base: ratatui::style::Style,
    ) -> Option<Self> {
        let area = self.region;
        if area
            .positions()
            .zip(&self.cells)
            .any(|(at, cell)| buffer[at] != *cell)
        {
            return None;
        }
        for at in area.positions() {
            buffer[at].reset();
            buffer[at].set_style(base);
        }
        Some(self)
    }
}
impl Pixels {
    fn of(frame: &Frame, background: impl Fn([u8; 4], u32, u32) -> [u8; 3]) -> Self {
        let mut rgb = Vec::with_capacity(frame.rgba.len() / 4 * 3);
        for (index, pixel) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
            let index = index as u32;
            rgb.extend(background(*pixel, index % frame.width, index / frame.width));
        }
        Self {
            width: frame.width,
            height: frame.height,
            rgb,
        }
    }
    fn cropped(self, [x, y, width, height]: [u32; 4]) -> Self {
        let (width, height) = (width.min(self.width - x), height.min(self.height - y));
        let rgb = (y..y + height)
            .flat_map(|row| {
                let start = ((row * self.width + x) * 3) as usize;
                self.rgb[start..start + width as usize * 3].iter().copied()
            })
            .collect();
        Self { width, height, rgb }
    }
    /// Bilinear, in 8-bit fixed point.
    fn resized(self, width: u32, height: u32) -> Self {
        if (width, height) == (self.width, self.height) {
            return self;
        }
        let axis = |to: u32, from: u32| -> Vec<(usize, usize, u32)> {
            (0..to)
                .map(|at| {
                    let place = (u64::from(2 * at + 1) * u64::from(from) * 128 / u64::from(to))
                        .saturating_sub(128)
                        .min(u64::from(from - 1) * 256);
                    let low = (place >> 8) as usize;
                    let high = (low + 1).min(from as usize - 1);
                    (low, high, (place & 255) as u32)
                })
                .collect()
        };
        let columns = axis(width, self.width);
        let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
        let stride = self.width as usize * 3;
        for (top, bottom, down) in axis(height, self.height) {
            let (top, bottom) = (&self.rgb[top * stride..], &self.rgb[bottom * stride..]);
            for &(left, right, across) in &columns {
                for channel in 0..3 {
                    let mix = |row: &[u8]| {
                        u32::from(row[left * 3 + channel]) * (256 - across)
                            + u32::from(row[right * 3 + channel]) * across
                    };
                    rgb.push(((mix(top) * (256 - down) + mix(bottom) * down) >> 16) as u8);
                }
            }
        }
        Self { width, height, rgb }
    }
}

/// What the terminal shows and has.
struct Screen {
    shown: Vec<Shown>,
    /// Kitty only: numbers of the pictures it holds, the latest used last.
    held: Vec<u32>,
    /// The screen they were sent for.
    size: Rect,
}
impl Screen {
    fn has(&self, id: u32, screen: Rect) -> bool {
        self.size == screen && self.held.contains(&id)
    }
}
/// Pictures out of view that the terminal still keeps.
const HELD: usize = 64;
fn state() -> std::sync::MutexGuard<'static, Screen> {
    SCREEN.lock().unwrap_or_else(|error| error.into_inner())
}
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done,
    /// The old picture was wiped together with the text: draw everything again.
    Redraw,
}
/// Bring the screen in line with what the last frame wanted.
pub fn show(wanted: Vec<Picture>) -> std::io::Result<Outcome> {
    let Some(protocol) = protocol() else {
        return Ok(Outcome::Done);
    };
    let mut screen = state();
    let new: Vec<Shown> = wanted.iter().map(|picture| picture.shown).collect();
    if screen.shown == new {
        return Ok(Outcome::Done);
    }
    let mut out = std::io::stdout();
    let mut bytes = Vec::new();
    match protocol {
        Protocol::Sixel => {
            // Sixels stay until text or pixels replace them. A picture in the same place does.
            let stays = |old: &Shown| {
                new.iter()
                    .any(|new| (new.area, new.screen) == (old.area, old.screen))
            };
            if !screen.shown.iter().all(stays) {
                screen.shown.clear();
                out.write_all(b"\x1b[m\x1b[2J")?;
                out.flush()?;
                return Ok(Outcome::Redraw);
            }
            for picture in &wanted {
                if let Some(pixels) = picture
                    .pixels
                    .as_ref()
                    .filter(|_| !screen.shown.contains(&picture.shown))
                {
                    let area = picture.shown.area;
                    write!(bytes, "\x1b7\x1b[{};{}H", area.y + 1, area.x + 1)?;
                    sixel(&mut bytes, pixels)?;
                    bytes.extend(b"\x1b8");
                }
            }
        }
        Protocol::Kitty => kitty_screen(&mut bytes, &mut screen, &wanted)?,
    }
    screen.shown = new;
    out.write_all(&bytes)?;
    out.flush()?;
    Ok(Outcome::Done)
}
fn kitty_screen(out: &mut Vec<u8>, screen: &mut Screen, wanted: &[Picture]) -> std::io::Result<()> {
    let forget = |out: &mut Vec<u8>, id: u32| write!(out, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\");
    let size = wanted.first().map_or(screen.size, |p| p.shown.screen);
    if size != screen.size {
        // The terminal was cleared; what it still holds is anyone's guess.
        for id in screen.held.drain(..) {
            forget(out, id)?;
        }
        screen.shown.clear();
        screen.size = size;
    }
    let of = |list: &[Shown], number: u32| -> Vec<Shown> {
        list.iter()
            .filter(|shown| id(shown.key) == number)
            .copied()
            .collect()
    };
    let mut done: Vec<u32> = Vec::new();
    let new: Vec<Shown> = wanted.iter().map(|picture| picture.shown).collect();
    for picture in wanted {
        let number = id(picture.shown.key);
        if done.contains(&number) {
            continue;
        }
        done.push(number);
        let places = of(&new, number);
        let old = of(&screen.shown, number);
        let held = screen.held.contains(&number);
        screen.held.retain(|held| *held != number);
        screen.held.push(number);
        if held && places == old {
            continue;
        }
        let mut rest = places.as_slice();
        if held {
            if !old.is_empty() {
                write!(out, "\x1b_Ga=d,d=i,i={number},q=2\x1b\\")?;
            }
        } else if let Some(pixels) = &picture.pixels {
            if let ([only], None) = (rest, rest[0].crop) {
                write!(out, "\x1b7\x1b[{};{}H", only.area.y + 1, only.area.x + 1)?;
                kitty(out, pixels, Some(only.area), number)?;
                out.extend(b"\x1b8");
                rest = &[];
            } else {
                kitty(out, pixels, None, number)?;
            }
        }
        for place in rest {
            let area = place.area;
            write!(
                out,
                "\x1b7\x1b[{};{}H\x1b_Ga=p,i={number}",
                area.y + 1,
                area.x + 1
            )?;
            if let Some([x, y, w, h]) = place.crop {
                write!(out, ",x={x},y={y},w={w},h={h}")?;
            }
            write!(
                out,
                ",c={},r={},C=1,q=2\x1b\\\x1b8",
                area.width, area.height
            )?;
        }
    }
    // Only after its replacement is up, so that a video does not flicker.
    let mut gone: Vec<u32> = Vec::new();
    for old in &screen.shown {
        let number = id(old.key);
        if done.contains(&number) || gone.contains(&number) {
            continue;
        }
        gone.push(number);
        if old.keep {
            write!(out, "\x1b_Ga=d,d=i,i={number},q=2\x1b\\")?;
        } else {
            forget(out, number)?;
            screen.held.retain(|held| *held != number);
        }
    }
    while screen.held.len() > HELD.max(done.len()) {
        let oldest = screen.held.remove(0);
        forget(out, oldest)?;
    }
    Ok(())
}
/// Take the pictures away before another program, or the shell, gets the screen.
pub fn hide() {
    let mut screen = state();
    screen.shown.clear();
    let held = std::mem::take(&mut screen.held);
    if protocol() == Some(Protocol::Kitty) && !held.is_empty() {
        let mut out = std::io::stdout();
        for id in held {
            let _ = write!(out, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\");
        }
        let _ = out.flush();
    }
}
/// Image numbers are shared with other programs in the same window; zero is not one.
fn id(key: u64) -> u32 {
    (key as u32 & 0x7fff_ffff) | 0x4000_0000
}
/// Sends a picture, and shows all of it in an area if one is given.
fn kitty(out: &mut Vec<u8>, pixels: &Pixels, area: Option<Rect>, id: u32) -> std::io::Result<()> {
    use base64::Engine;
    let png = metis_engine::media::png(pixels.width, pixels.height, &pixels.rgb)
        .map_err(std::io::Error::other)?;
    let data = base64::engine::general_purpose::STANDARD.encode(png);
    let mut chunks = data.as_bytes().chunks(4096).peekable();
    let mut first = true;
    while let Some(chunk) = chunks.next() {
        let more = u8::from(chunks.peek().is_some());
        if first {
            match area {
                Some(area) => write!(
                    out,
                    "\x1b_Ga=T,f=100,i={id},c={},r={},C=1,q=2,m={more};",
                    area.width, area.height
                )?,
                None => write!(out, "\x1b_Ga=t,f=100,i={id},q=2,m={more};")?,
            }
        } else {
            write!(out, "\x1b_Gm={more},q=2;")?;
        }
        first = false;
        out.extend(chunk);
        out.extend(b"\x1b\\");
    }
    Ok(())
}

const COLORS: usize = 256;
fn bin(pixel: [i32; 3]) -> usize {
    let [r, g, b] = pixel.map(|v| (v.clamp(0, 255) >> 3) as usize);
    r << 10 | g << 5 | b
}
/// Up to 256 colors and the color of every pixel (median cut over 15-bit bins).
fn palette(pixels: &Pixels) -> (Vec<[u8; 3]>, Vec<u8>) {
    const BAYER: [[i32; 4]; 4] = [
        [-8, 0, -6, 2],
        [4, -4, 6, -2],
        [-5, 3, -7, 1],
        [7, -1, 5, -3],
    ];
    let samples = pixels.rgb.as_chunks::<3>().0;
    let width = pixels.width as usize;
    let mut bins: Vec<usize> = samples.iter().map(|p| bin(p.map(i32::from))).collect();
    let mut seen = vec![false; 1 << 15];
    let mut distinct = 0;
    for &bin in &bins {
        distinct += usize::from(!std::mem::replace(&mut seen[bin], true));
    }
    if distinct > COLORS {
        // Smooth gradients would show steps: spread them.
        for (index, (bin_, pixel)) in bins.iter_mut().zip(samples).enumerate() {
            let shift = BAYER[index / width % 4][index % width % 4];
            *bin_ = bin(pixel.map(|v| i32::from(v) + shift));
        }
    }
    let mut totals = vec![[0u64; 4]; 1 << 15];
    for (&bin, pixel) in bins.iter().zip(samples) {
        let total = &mut totals[bin];
        total[0] += 1;
        for channel in 0..3 {
            total[channel + 1] += u64::from(pixel[channel]);
        }
    }
    let channel = |bin: usize, channel: usize| bin >> (10 - 5 * channel) & 31;
    // The channel in which a group of bins differs most, and by how much.
    let spread = |group: &[usize]| {
        (0..3)
            .map(|c| {
                let values = group.iter().map(|&bin| channel(bin, c));
                let low = values.clone().min().unwrap_or(0);
                (values.max().unwrap_or(0) - low, c)
            })
            .max()
            .unwrap_or((0, 0))
    };
    let weight = |group: &[usize]| group.iter().map(|&bin| totals[bin][0]).sum::<u64>();
    let used: Vec<usize> = (0..totals.len()).filter(|&b| totals[b][0] > 0).collect();
    let rank = |group: Vec<usize>| {
        let (range, axis) = spread(&group);
        // Large areas first, but a small one with very different colors still gets some.
        let score = range as u64 * ((weight(&group) as f64).sqrt() as u64 + 1);
        (score, axis, group)
    };
    let mut groups = vec![rank(used)];
    while groups.len() < COLORS {
        let Some(at) = (0..groups.len())
            .filter(|&i| groups[i].0 > 0)
            .max_by_key(|&i| groups[i].0)
        else {
            break;
        };
        let (_, axis, mut group) = groups.swap_remove(at);
        group.sort_unstable_by_key(|&bin| channel(bin, axis));
        let half = weight(&group) / 2;
        let mut sum = 0;
        let cut = group
            .iter()
            .position(|&bin| {
                sum += totals[bin][0];
                sum >= half
            })
            .map_or(1, |at| (at + 1).clamp(1, group.len() - 1));
        let rest = group.split_off(cut);
        groups.push(rank(group));
        groups.push(rank(rest));
    }
    let mut index_of = vec![0u8; 1 << 15];
    let colors = groups
        .iter()
        .enumerate()
        .map(|(index, (_, _, group))| {
            let mut total = [0u64; 4];
            for &bin in group {
                index_of[bin] = index as u8;
                for (sum, value) in total.iter_mut().zip(totals[bin]) {
                    *sum += value;
                }
            }
            [1, 2, 3].map(|c| (total[c] / total[0].max(1)) as u8)
        })
        .collect();
    (colors, bins.into_iter().map(|bin| index_of[bin]).collect())
}
fn sixel(out: &mut Vec<u8>, pixels: &Pixels) -> std::io::Result<()> {
    let (colors, indexes) = palette(pixels);
    let width = pixels.width as usize;
    write!(out, "\x1bP0;1;0q\"1;1;{};{}", pixels.width, pixels.height)?;
    for (index, color) in colors.iter().enumerate() {
        let [r, g, b] = color.map(|v| (u32::from(v) * 100 + 127) / 255);
        write!(out, "#{index};2;{r};{g};{b}")?;
    }
    let mut rows = vec![0u8; colors.len() * width];
    for band in indexes.chunks(width * 6) {
        let mut used = [false; COLORS];
        for (at, &color) in band.iter().enumerate() {
            used[usize::from(color)] = true;
            rows[usize::from(color) * width + at % width] |= 1 << (at / width);
        }
        for color in (0..colors.len()).filter(|&color| used[color]) {
            write!(out, "#{color}")?;
            let row = &mut rows[color * width..][..width];
            let end = row.iter().rposition(|&bits| bits != 0).map_or(0, |n| n + 1);
            for run in row[..end].chunk_by(|a, b| a == b) {
                let symbol = 63 + run[0];
                if run.len() > 3 {
                    write!(out, "!{}", run.len())?;
                    out.push(symbol);
                } else {
                    out.extend(std::iter::repeat_n(symbol, run.len()));
                }
            }
            row.fill(0);
            out.push(b'$');
        }
        out.push(b'-');
    }
    out.extend(b"\x1b\\");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_answers_choose_the_protocol_and_cell_size() {
        let windows = parse(b"\x1b[6;20;10t\x1b[?61;4;6;7;14;21;22;23;24;28;32;42c");
        assert_eq!(windows.protocol, Some(Protocol::Sixel));
        assert_eq!(windows.cell, Some((10, 20)));
        let kitty = parse(b"\x1b_Gi=31;OK\x1b\\\x1b[6;18;9t\x1b[?62;c");
        assert_eq!(kitty.protocol, Some(Protocol::Kitty));
        assert_eq!(kitty.cell, Some((9, 18)));
        // 4 as the terminal class is not the Sixel attribute, and 64 is not 4.
        for reply in [
            b"\x1b[?4;64c".as_slice(),
            b"\x1b[?1;2c",
            b"\x1b_Gi=31;ENOTSUPPORTED:no\x1b\\\x1b[?62c",
            b"",
            b"\x1b[6;0;0t\x1b[?62c",
            b"\x1b[6;99999999;x\xff",
        ] {
            assert_eq!(parse(reply), Support::default(), "{reply:?}");
        }
        assert!(complete(b"typed\x1b[6;20;10t\x1b[?62;4c"));
        assert!(!complete(b"\x1b[6;20;10t\x1b[?62;4"));
    }
    #[test]
    fn multiplexers_are_not_asked_for_the_kitty_protocol() {
        assert!(hinted("xterm-kitty", false, false, ""));
        assert!(hinted("xterm-256color", false, false, "WezTerm"));
        assert!(!hinted("xterm-256color", false, false, ""));
        assert!(!hinted("tmux-256color", false, true, ""));
        assert!(!hinted("xterm-kitty", true, true, ""));
    }
    fn gradient(width: u32, height: u32) -> Pixels {
        let rgb = (0..height)
            .flat_map(|y| {
                (0..width)
                    .flat_map(move |x| [(x * 255 / width) as u8, (y * 255 / height) as u8, 90])
            })
            .collect();
        Pixels { width, height, rgb }
    }
    /// Reads the encoder's own subset of Sixel back into pixels.
    fn decode(data: &[u8]) -> Pixels {
        let text = std::str::from_utf8(data).unwrap();
        let body = text.strip_prefix("\x1bP0;1;0q\"1;1;").unwrap();
        let body = body.strip_suffix("\x1b\\").unwrap();
        let bytes = body.as_bytes();
        let mut at = 0;
        let number = |at: &mut usize| {
            let start = *at;
            while *at < bytes.len() && bytes[*at].is_ascii_digit() {
                *at += 1;
            }
            body[start..*at].parse::<u32>().unwrap()
        };
        let width = number(&mut at);
        at += 1;
        let height = number(&mut at);
        let mut colors = std::collections::HashMap::new();
        let mut rgb = vec![7; (width * height * 3) as usize];
        let (mut color, mut x, mut band) = ([0; 3], 0, 0);
        while at < bytes.len() {
            let byte = bytes[at];
            at += 1;
            let mut run = 1;
            let symbol = match byte {
                b'#' => {
                    let index = number(&mut at);
                    if bytes[at] == b';' {
                        at += 3;
                        let r = number(&mut at);
                        at += 1;
                        let g = number(&mut at);
                        at += 1;
                        let b = number(&mut at);
                        colors.insert(index, [r, g, b].map(|v| (v * 255 / 100) as u8));
                    } else {
                        color = colors[&index];
                    }
                    continue;
                }
                b'$' => {
                    x = 0;
                    continue;
                }
                b'-' => {
                    (x, band) = (0, band + 1);
                    continue;
                }
                b'!' => {
                    run = number(&mut at);
                    at += 1;
                    bytes[at - 1]
                }
                other => other,
            };
            for _ in 0..run {
                for bit in (0..6).filter(|bit| (symbol - 63) >> bit & 1 == 1) {
                    let offset = (((band * 6 + bit) * width + x) * 3) as usize;
                    rgb[offset..offset + 3].copy_from_slice(&color);
                }
                x += 1;
            }
        }
        Pixels { width, height, rgb }
    }
    fn worst(a: &Pixels, b: &Pixels) -> u8 {
        assert_eq!((a.width, a.height), (b.width, b.height));
        a.rgb
            .iter()
            .zip(&b.rgb)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap()
    }
    #[test]
    fn sixels_reproduce_every_pixel_closely() {
        for (width, height) in [(1, 1), (7, 13), (200, 100)] {
            let pixels = gradient(width, height);
            let mut out = Vec::new();
            sixel(&mut out, &pixels).unwrap();
            assert!(worst(&pixels, &decode(&out)) < 32, "{width}x{height}");
        }
        // Few colors are kept as they are, up to Sixel's percent steps.
        let flat = Pixels {
            width: 20,
            height: 9,
            rgb: [255, 0, 0]
                .repeat(90)
                .into_iter()
                .chain([20, 40, 60].repeat(90))
                .collect(),
        };
        let mut out = Vec::new();
        sixel(&mut out, &flat).unwrap();
        assert!(worst(&flat, &decode(&out)) <= 3);
        assert!(out.len() < 150, "{}", out.len());
    }
    #[test]
    fn kitty_data_is_chunked_and_silent() {
        let mut out = Vec::new();
        let noise = Pixels {
            width: 80,
            height: 80,
            rgb: (0..80u32 * 80 * 3)
                .map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8)
                .collect(),
        };
        kitty(&mut out, &noise, Some(Rect::new(3, 4, 5, 6)), id(0)).unwrap();
        let text = String::from_utf8(out).unwrap();
        let chunks: Vec<_> = text.split_terminator("\x1b\\").collect();
        assert!(chunks.len() > 1);
        assert!(chunks[0].starts_with("\x1b_Ga=T,f=100,i=1073741824,c=5,r=6,C=1,q=2,m=1;iVBOR"));
        for (index, chunk) in chunks.iter().enumerate() {
            let (keys, data) = chunk.split_once(';').unwrap();
            assert!(data.len() <= 4096 && keys.contains("q=2"));
            assert_eq!(keys.contains("m=0"), index == chunks.len() - 1);
        }
    }
    #[test]
    fn samples_are_fitted_scaled_and_bounded() {
        assert_eq!(within(4000, 1000, 1_000_000), (2000, 500));
        assert_eq!(within(10, 10, 1000), (10, 10));
        let frame = Frame {
            original_width: 200,
            original_height: 100,
            width: 200,
            height: 100,
            rgba: vec![0; 200 * 100 * 4],
        };
        let (wide, high, area) = fit(&frame, Rect::new(0, 2, 40, 30), (10, 20));
        assert_eq!((wide, high, area), (400, 200, Rect::new(0, 2, 40, 10)));
        let (wide, high, area) = fit(&frame, Rect::new(0, 2, 40, 3), (10, 20));
        assert_eq!((wide, high, area), (120, 60, Rect::new(14, 2, 12, 3)));
        let doubled = gradient(20, 10).resized(40, 20);
        assert_eq!(doubled.rgb.len(), 40 * 20 * 3);
        assert!(worst(&gradient(20, 10), &doubled.resized(20, 10)) <= 13);
        let one = Pixels {
            width: 1,
            height: 1,
            rgb: vec![9, 8, 7],
        };
        assert_eq!(one.resized(3, 2).rgb, [9, 8, 7].repeat(6));
    }
}
