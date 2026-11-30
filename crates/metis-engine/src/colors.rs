//! CSS colors shared by layout and terminal presentation.
/// Terminal cells have no real compositing, so a translucent color is flattened
/// against the extreme it is most likely drawn over: dark colors (shadows,
/// skeleton blocks, scrims) over white, light colors over black. Dropping the
/// alpha instead turned `rgba(0,0,0,.11)` placeholders into solid black.
pub fn rgb(value: &str) -> Option<(u8, u8, u8)> {
    let (color, alpha) = rgba(value)?;
    if alpha >= 1.0 {
        return Some(color);
    }
    let luminance =
        0.299 * f32::from(color.0) + 0.587 * f32::from(color.1) + 0.114 * f32::from(color.2);
    let backdrop = if luminance < 128.0 { 255.0 } else { 0.0 };
    let mix = |c: u8| {
        (f32::from(c) * alpha + backdrop * (1.0 - alpha))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Some((mix(color.0), mix(color.1), mix(color.2)))
}

fn rgba(value: &str) -> Option<((u8, u8, u8), f32)> {
    let value = value.trim().to_ascii_lowercase();
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        if hex.len() == 4 && hex.ends_with('0') || hex.len() == 8 && hex.ends_with("00") {
            return None;
        }
        return match hex.len() {
            3 | 4 => {
                let mut channels = hex
                    .chars()
                    .take(3)
                    .map(|c| c.to_digit(16).map(|n| n as u8 * 17));
                let color = (channels.next()??, channels.next()??, channels.next()??);
                let alpha = hex
                    .chars()
                    .nth(3)
                    .map_or(Some(1.0), |c| Some(c.to_digit(16)? as f32 / 15.0))?;
                Some((color, alpha))
            }
            6 | 8 => {
                let n = u32::from_str_radix(&hex[..6], 16).ok()?;
                let alpha = if hex.len() == 8 {
                    f32::from(u8::from_str_radix(&hex[6..], 16).ok()?) / 255.0
                } else {
                    1.0
                };
                Some((((n >> 16) as u8, (n >> 8) as u8, n as u8), alpha))
            }
            _ => None,
        };
    }
    if let Ok(color) = cssparser::color::parse_named_color(&value) {
        return Some((color, 1.0));
    }
    let (function, arguments) = value.split_once('(')?;
    let args: Vec<_> = arguments
        .strip_suffix(')')?
        .split([',', ' ', '/'])
        .filter(|s| !s.is_empty())
        .collect();
    if args.len() < 3 {
        return None;
    }
    if args
        .get(3)
        .is_some_and(|alpha| matches!(*alpha, "0" | "0.0" | "0%"))
    {
        return None;
    }
    let number = |s: &str| -> Option<f32> {
        let n = s.parse::<f32>().ok()?;
        n.is_finite().then_some(n)
    };
    let byte = |n: f32| n.round().clamp(0.0, 255.0) as u8;
    let alpha = match args.get(3) {
        None => 1.0,
        Some(a) => match a.strip_suffix('%') {
            Some(p) => number(p)? / 100.0,
            None => number(a)?,
        }
        .clamp(0.0, 1.0),
    };
    if matches!(function, "rgb" | "rgba") {
        let channel = |s: &str| -> Option<u8> {
            Some(byte(if let Some(p) = s.strip_suffix('%') {
                number(p)? * 2.55
            } else {
                number(s)?
            }))
        };
        return Some((
            (channel(args[0])?, channel(args[1])?, channel(args[2])?),
            alpha,
        ));
    }
    if matches!(function, "hsl" | "hsla") {
        let hue = number(args[0].trim_end_matches("deg"))?.rem_euclid(360.0) / 60.0;
        let s = (number(args[1].strip_suffix('%')?)? / 100.0).clamp(0.0, 1.0);
        let l = (number(args[2].strip_suffix('%')?)? / 100.0).clamp(0.0, 1.0);
        let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
        let (r, g, b) = match hue as u8 {
            0 => (chroma, x, 0.0),
            1 => (x, chroma, 0.0),
            2 => (0.0, chroma, x),
            3 => (0.0, x, chroma),
            4 => (x, 0.0, chroma),
            _ => (chroma, 0.0, x),
        };
        let m = l - chroma / 2.0;
        return Some((
            (
                byte((r + m) * 255.0),
                byte((g + m) * 255.0),
                byte((b + m) * 255.0),
            ),
            alpha,
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn css_palette_and_color_notations() {
        assert_eq!(rgb("rebeccapurple"), Some((102, 51, 153)));
        assert_eq!(rgb("#f80"), Some((255, 136, 0)));
        assert_eq!(rgb("rgb(100% 0% 50%)"), Some((255, 0, 128)));
        assert_eq!(rgb("hsl(120 100% 50%)"), Some((0, 255, 0)));
        assert_eq!(rgb("rgb(NaN 1 2)"), None);
        assert_eq!(rgb("currentColor"), None);
        assert_eq!(rgb("#a😀éa"), None);
        assert_eq!(rgb("rgba(0,0,0,0)"), None);
        assert_eq!(rgb("#0000"), None);
    }

    #[test]
    fn translucent_colors_are_flattened_instead_of_becoming_opaque() {
        // MUI skeleton blocks: a light grey, not black.
        assert_eq!(rgb("rgba(0, 0, 0, 0.11)"), Some((227, 227, 227)));
        assert_eq!(rgb("rgb(0 0 0 / 11%)"), Some((227, 227, 227)));
        assert_eq!(rgb("#0000001c"), Some((227, 227, 227)));
        // A light overlay flattens toward black, not white.
        assert_eq!(rgb("rgba(255,255,255,0.1)"), Some((26, 26, 26)));
        assert_eq!(rgb("rgba(10,20,30,1)"), Some((10, 20, 30)));
        assert_eq!(rgb("hsla(0, 0%, 0%, 0.5)"), Some((128, 128, 128)));
        assert_eq!(rgb("rgba(0,0,0,foo)"), None);
    }
}
