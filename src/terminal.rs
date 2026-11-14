use ratatui::style::Color;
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
        )
    }
    fn from_values(term: &str, colorterm: &str, no_color: bool) -> Self {
        if no_color || term == "dumb" || term.starts_with("vt") {
            Self::Mono
        } else if term == "linux" {
            Self::Ansi16
        } else if matches!(colorterm, "truecolor" | "24bit") || term.ends_with("-direct") {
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
        if self == Self::Ansi256 {
            let cube = |v: u8| ((v as u32 * 5 + 127) / 255) as u8;
            return Some(Color::Indexed(16 + 36 * cube(r) + 6 * cube(g) + cube(b)));
        }
        let palette = [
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
        palette
            .into_iter()
            .min_by_key(|(_, (pr, pg, pb))| {
                let dr = r as i32 - pr;
                let dg = g as i32 - pg;
                let db = b as i32 - pb;
                dr * dr + dg * dg + db * db
            })
            .map(|(color, _)| color)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capabilities_and_quantization() {
        assert_eq!(Depth::from_values("linux", "", false), Depth::Ansi16);
        assert_eq!(
            Depth::from_values("xterm-256color", "", false),
            Depth::Ansi256
        );
        assert_eq!(
            Depth::from_values("xterm", "truecolor", false),
            Depth::TrueColor
        );
        assert_eq!(Depth::from_values("xterm", "truecolor", true), Depth::Mono);
        assert_eq!(Depth::Mono.color(Color::Red), None);
        assert!(
            matches!(Depth::Ansi16.color(Color::Rgb(20,40,60)),Some(c) if !matches!(c,Color::Rgb(..)|Color::Indexed(..)))
        );
    }
}
