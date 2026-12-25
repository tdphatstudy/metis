use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};
use std::sync::atomic::{AtomicBool, Ordering};

static MOUSE: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Take over the terminal. `restore` gives it back.
pub fn enter() -> std::io::Result<()> {
    crossterm::terminal::enable_raw_mode()?;
    ACTIVE.store(true, Ordering::Relaxed);
    push_title();
    crossterm::execute!(
        std::io::stdout(),
        crossterm::terminal::EnterAlternateScreen,
        crossterm::event::EnableBracketedPaste
    )?;
    crate::graphics::detect();
    Ok(())
}
/// Give the terminal back as it was found. Only the first call after `enter` acts, so a
/// panic message printed afterwards is not moved or cleared by the later cleanup.
pub fn restore() {
    if !ACTIVE.swap(false, Ordering::Relaxed) {
        return;
    }
    crate::graphics::hide();
    let _ = crossterm::terminal::disable_raw_mode();
    let _ = crossterm::execute!(
        std::io::stdout(),
        crossterm::event::DisableMouseCapture,
        crossterm::event::DisableBracketedPaste,
        crossterm::terminal::LeaveAlternateScreen,
        crossterm::cursor::Show
    );
    pop_title();
}
/// A panic on the main thread ends Metis: show its message on the normal screen. Other
/// threads report through their own channels, and printing would garble the live screen.
pub fn install_panic_hook() {
    let main = std::thread::current().id();
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() == main {
            restore();
            report(info);
        }
    }));
}
/// Ask the terminal to report mouse clicks and the wheel, or stop. While it is on,
/// the terminal's own text selection needs Shift. Returns whether anything changed.
pub fn set_mouse(on: bool) -> bool {
    if MOUSE.swap(on, Ordering::Relaxed) == on {
        return false;
    }
    let mut out = std::io::stdout();
    let _ = if on {
        crossterm::execute!(out, crossterm::event::EnableMouseCapture)
    } else {
        crossterm::execute!(out, crossterm::event::DisableMouseCapture)
    };
    true
}
static TITLE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// Terminals that print an unknown escape sequence instead of ignoring it.
fn titles_unsupported() -> bool {
    matches!(
        std::env::var("TERM").as_deref(),
        Ok("linux" | "dumb") | Err(_)
    )
}
/// Remember the title the terminal had, so that it can be put back on exit (xterm title stack).
fn push_title() {
    if !titles_unsupported() {
        use std::io::Write;
        let mut out = std::io::stdout();
        let _ = out.write_all(b"\x1b[22;0t");
        let _ = out.flush();
    }
}
fn pop_title() {
    if !titles_unsupported() {
        use std::io::Write;
        let mut out = std::io::stdout();
        let _ = out.write_all(b"\x1b[23;0t");
        let _ = out.flush();
    }
}
/// Set the window title, once per change. `title` must already be free of control characters.
pub fn set_title(title: &str) {
    if titles_unsupported() {
        return;
    }
    let mut last = TITLE.lock().unwrap_or_else(|error| error.into_inner());
    if *last != title {
        let _ = crossterm::execute!(std::io::stdout(), crossterm::terminal::SetTitle(title));
        *last = title.to_string();
    }
}
/// Put `text` on the system clipboard through the terminal (OSC 52). Terminals that do not
/// allow it ignore the sequence, so the caller cannot tell whether it worked.
pub fn copy(text: &str) {
    use base64::Engine;
    use std::io::Write;
    let mut out = std::io::stdout();
    let encoded = base64::engine::general_purpose::STANDARD.encode(text);
    let _ = write!(out, "\x1b]52;c;{encoded}\x07");
    let _ = out.flush();
}
pub fn mouse() -> bool {
    MOUSE.load(Ordering::Relaxed)
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Depth {
    Mono,
    Ansi16,
    Ansi256,
    TrueColor,
}
impl Depth {
    pub fn detect() -> Self {
        Self::from_values(
            &std::env::var("TERM").unwrap_or_default(),
            &std::env::var("COLORTERM").unwrap_or_default(),
            std::env::var_os("NO_COLOR").is_some(),
            std::env::var_os("WT_SESSION").is_some(),
        )
    }
    fn from_values(term: &str, colorterm: &str, no_color: bool, windows_terminal: bool) -> Self {
        if no_color || term == "dumb" || term.starts_with("vt") {
            Self::Mono
        } else if term == "linux" {
            Self::Ansi16
        } else if matches!(colorterm, "truecolor" | "24bit") || term.ends_with("-direct")
            // Windows Terminal supports RGB but does not set COLORTERM. Inside
            // tmux or screen TERM differs and RGB may not pass through.
            || (windows_terminal && term.starts_with("xterm"))
        {
            Self::TrueColor
        } else if term.contains("256color") {
            Self::Ansi256
        } else {
            Self::Ansi16
        }
    }
    pub fn color(self, color: Color) -> Option<Color> {
        if self == Self::Mono {
            return None;
        }
        let Color::Rgb(r, g, b) = color else {
            return Some(color);
        };
        if self == Self::TrueColor {
            return Some(color);
        }
        Some(self.nearest((r, g, b)).0)
    }
    /// The closest color this terminal can show, and the RGB value it shows.
    fn nearest(self, color: Rgb) -> (Color, Rgb) {
        let (r, g, b) = color;
        match self {
            Self::Ansi256 => {
                let level = |v: u8| {
                    (0..6)
                        .min_by_key(|&i| CUBE[i].abs_diff(v))
                        .unwrap_or_default()
                };
                let (ri, gi, bi) = (level(r), level(g), level(b));
                let cube = (CUBE[ri], CUBE[gi], CUBE[bi]);
                let mean = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
                let step = (mean.saturating_sub(3) / 10).min(23) as u8;
                let gray = (8 + 10 * step, 8 + 10 * step, 8 + 10 * step);
                if distance(color, gray) < distance(color, cube) {
                    (Color::Indexed(232 + step), gray)
                } else {
                    (Color::Indexed((16 + 36 * ri + 6 * gi + bi) as u8), cube)
                }
            }
            Self::Ansi16 => ANSI16
                .into_iter()
                .min_by_key(|(_, shown)| distance(color, *shown))
                .unwrap_or((Color::White, (255, 255, 255))),
            Self::Mono | Self::TrueColor => (Color::Rgb(r, g, b), color),
        }
    }
    /// Text color for a backdrop, after both were reduced to what the terminal
    /// shows. Reduction may merge two distinct colors, and some pages choose
    /// faint text, so the color moves toward black or white until it is legible.
    fn readable(self, text: Rgb, backdrop: Rgb, shown: Rgb) -> Color {
        use metis_engine::colors::contrast;
        let wanted = contrast(text, backdrop).clamp(MIN_CONTRAST, GOOD_CONTRAST);
        let black = contrast((0, 0, 0), shown) > contrast((255, 255, 255), shown);
        let end = if black { 0.0 } else { 255.0 };
        for step in 0..=10 {
            let mix = |v: u8| (f32::from(v) + (end - f32::from(v)) * step as f32 / 10.0) as u8;
            let (color, value) = self.nearest((mix(text.0), mix(text.1), mix(text.2)));
            if contrast(value, shown) >= wanted {
                return color;
            }
        }
        self.nearest(if black { (0, 0, 0) } else { (255, 255, 255) })
            .0
    }
    /// Reduces a painted page area from RGB to this terminal's colors.
    pub fn settle(self, buffer: &mut Buffer, area: Rect) {
        if self == Self::Mono {
            return;
        }
        // A screen repeats few color pairs; blank cells need no text color.
        let mut seen = std::collections::HashMap::new();
        for position in area.intersection(buffer.area).positions() {
            let cell = &mut buffer[position];
            let decoration = cell
                .symbol()
                .chars()
                .all(|c| c.is_whitespace() || ('\u{2500}'..='\u{259f}').contains(&c));
            // Terminals dim by halving the color whatever is behind it, which hides the link
            // numbers on dark pages. Fade toward the backdrop here, as far as it stays legible.
            let faded = self != Self::Ansi16
                && !decoration
                && cell.modifier.contains(Modifier::DIM)
                && matches!((cell.fg, cell.bg), (Color::Rgb(..), Color::Rgb(..)));
            if faded {
                cell.modifier.remove(Modifier::DIM);
            }
            let key = (cell.fg, cell.bg, decoration, faded);
            let (fg, bg) = *seen.entry(key).or_insert_with(|| {
                let shown = match key.1 {
                    Color::Rgb(r, g, b) => Some(((r, g, b), self.nearest((r, g, b)))),
                    _ => None,
                };
                let fg = match (key.0, shown) {
                    (Color::Rgb(r, g, b), Some((backdrop, (_, shown)))) if !decoration => {
                        let fade = |v: u8, behind: u8| {
                            (f32::from(v) * (1.0 - FADE) + f32::from(behind) * FADE) as u8
                        };
                        let text = if key.3 {
                            (
                                fade(r, backdrop.0),
                                fade(g, backdrop.1),
                                fade(b, backdrop.2),
                            )
                        } else {
                            (r, g, b)
                        };
                        self.readable(text, backdrop, shown)
                    }
                    (Color::Rgb(r, g, b), _) => self.nearest((r, g, b)).0,
                    (other, _) => other,
                };
                (fg, shown.map_or(key.1, |(_, (color, _))| color))
            });
            cell.fg = fg;
            cell.bg = bg;
        }
    }
}
type Rgb = (u8, u8, u8);
/// Faint page text is raised to the first ratio; contrast a page did provide is
/// kept up to the second. They are the WCAG minimums for large and body text.
const MIN_CONTRAST: f32 = 3.0;
const GOOD_CONTRAST: f32 = 4.5;
/// How far dimmed text moves toward its backdrop.
const FADE: f32 = 0.45;
/// Channel levels of the xterm 6x6x6 color cube. They are not evenly spaced.
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];
const ANSI16: [(Color, Rgb); 16] = [
    (Color::Black, (0, 0, 0)),
    (Color::Red, (128, 0, 0)),
    (Color::Green, (0, 128, 0)),
    (Color::Yellow, (128, 128, 0)),
    (Color::Blue, (0, 0, 128)),
    (Color::Magenta, (128, 0, 128)),
    (Color::Cyan, (0, 128, 128)),
    (Color::Gray, (192, 192, 192)),
    (Color::DarkGray, (128, 128, 128)),
    (Color::LightRed, (255, 0, 0)),
    (Color::LightGreen, (0, 255, 0)),
    (Color::LightYellow, (255, 255, 0)),
    (Color::LightBlue, (0, 0, 255)),
    (Color::LightMagenta, (255, 0, 255)),
    (Color::LightCyan, (0, 255, 255)),
    (Color::White, (255, 255, 255)),
];
/// "Redmean" distance: close to perceived difference without leaving integers.
fn distance(a: Rgb, b: Rgb) -> i32 {
    let mean = (i32::from(a.0) + i32::from(b.0)) / 2;
    let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
    (((512 + mean) * d(a.0, b.0)) >> 8) + 4 * d(a.1, b.1) + (((767 - mean) * d(a.2, b.2)) >> 8)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capabilities_and_quantization() {
        assert_eq!(Depth::from_values("linux", "", false, false), Depth::Ansi16);
        assert_eq!(
            Depth::from_values("xterm-256color", "", false, false),
            Depth::Ansi256
        );
        assert_eq!(
            Depth::from_values("xterm", "truecolor", false, false),
            Depth::TrueColor
        );
        assert_eq!(
            Depth::from_values("xterm", "truecolor", true, false),
            Depth::Mono
        );
        assert_eq!(Depth::Mono.color(Color::Red), None);
        assert!(
            matches!(Depth::Ansi16.color(Color::Rgb(20,40,60)),Some(c) if !matches!(c,Color::Rgb(..)|Color::Indexed(..)))
        );
    }
    #[test]
    fn windows_terminal_shows_rgb_except_inside_multiplexers() {
        let depth = |term| Depth::from_values(term, "", false, true);
        assert_eq!(depth("xterm-256color"), Depth::TrueColor);
        assert_eq!(depth("tmux-256color"), Depth::Ansi256);
        assert_eq!(
            Depth::from_values("xterm-256color", "", true, true),
            Depth::Mono
        );
    }
    #[test]
    fn palette_reduction_uses_the_real_cube_levels_and_gray_ramp() {
        let shown = |color| Depth::Ansi256.nearest(color).1;
        // Even spacing mapped #333 to level one, which is displayed as #5f5f5f.
        assert_eq!(shown((51, 51, 51)), (48, 48, 48));
        assert_eq!(shown((245, 245, 245)), (238, 238, 238));
        assert_eq!(shown((255, 255, 255)), (255, 255, 255));
        assert_eq!(shown((0, 95, 215)), (0, 95, 215));
        for value in 0..=255u8 {
            let gray = shown((value, value, value)).0;
            assert!(gray.abs_diff(value) <= 11, "{value} {gray}");
        }
    }
    #[test]
    fn dimmed_text_fades_but_stays_legible() {
        use metis_engine::colors::contrast;
        let area = Rect::new(0, 0, 1, 1);
        let dimmed = |depth: Depth, fg: Rgb, bg: Rgb| {
            let mut buffer = Buffer::empty(area);
            buffer[(0, 0)]
                .set_symbol("7")
                .set_fg(Color::Rgb(fg.0, fg.1, fg.2))
                .set_bg(Color::Rgb(bg.0, bg.1, bg.2));
            buffer[(0, 0)].modifier = Modifier::DIM;
            depth.settle(&mut buffer, area);
            (buffer[(0, 0)].fg, buffer[(0, 0)].modifier)
        };
        for (text, behind) in [
            ((255, 255, 255), (0, 0, 0)),
            ((0, 0, 0), (255, 255, 255)),
            ((9, 105, 218), (13, 17, 23)),
            ((90, 90, 90), (0, 0, 0)),
        ] {
            let (Color::Rgb(r, g, b), modifier) = dimmed(Depth::TrueColor, text, behind) else {
                panic!("a true color stays one");
            };
            assert!(!modifier.contains(Modifier::DIM));
            assert!(contrast((r, g, b), behind) >= 3.0, "{text:?} {behind:?}");
            assert!(contrast((r, g, b), behind) <= contrast(text, behind).max(4.6));
        }
        // Sixteen colors leave no room to fade.
        let (_, modifier) = dimmed(Depth::Ansi16, (255, 255, 255), (0, 0, 0));
        assert!(modifier.contains(Modifier::DIM));
    }
    fn settled(depth: Depth, symbol: &str, fg: Rgb, bg: Rgb) -> (Color, Color) {
        let area = Rect::new(0, 0, 1, 1);
        let mut buffer = Buffer::empty(area);
        buffer[(0, 0)]
            .set_symbol(symbol)
            .set_fg(Color::Rgb(fg.0, fg.1, fg.2))
            .set_bg(Color::Rgb(bg.0, bg.1, bg.2));
        depth.settle(&mut buffer, area);
        (buffer[(0, 0)].fg, buffer[(0, 0)].bg)
    }
    fn value(color: Color) -> Rgb {
        match color {
            Color::Rgb(r, g, b) => (r, g, b),
            Color::Indexed(n) if n >= 232 => {
                let v = 8 + 10 * (n - 232);
                (v, v, v)
            }
            Color::Indexed(n) => {
                let n = usize::from(n - 16);
                (CUBE[n / 36], CUBE[n / 6 % 6], CUBE[n % 6])
            }
            named => ANSI16.iter().find(|(color, _)| *color == named).unwrap().1,
        }
    }
    #[test]
    fn text_stays_readable_on_every_color_depth() {
        let samples = [0, 40, 90, 128, 170, 215, 255];
        for depth in [Depth::Ansi16, Depth::Ansi256, Depth::TrueColor] {
            for r in samples {
                for g in samples {
                    for b in samples {
                        let backdrop = (r, g, b);
                        for text in [(r, g, b), (b, r, g), (120, 120, 120), (255, 255, 255)] {
                            let (fg, bg) = settled(depth, "x", text, backdrop);
                            let ratio = metis_engine::colors::contrast(value(fg), value(bg));
                            assert!(ratio >= MIN_CONTRAST, "{depth:?} {text:?} {backdrop:?}");
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn readable_text_and_border_colors_are_not_changed() {
        let blue = (26, 13, 171);
        assert_eq!(
            settled(Depth::TrueColor, "x", blue, (255, 255, 255)).0,
            Color::Rgb(26, 13, 171)
        );
        assert_eq!(
            settled(Depth::TrueColor, "─", (238, 238, 238), (255, 255, 255)).0,
            Color::Rgb(238, 238, 238)
        );
    }
}
