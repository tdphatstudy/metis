//! CSS colors shared by layout and terminal presentation.
pub fn rgb(value: &str) -> Option<(u8, u8, u8)> {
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
                Some((channels.next()??, channels.next()??, channels.next()??))
            }
            6 | 8 => {
                let n = u32::from_str_radix(&hex[..6], 16).ok()?;
                Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
            }
            _ => None,
        };
    }
    if let Ok(color) = cssparser::color::parse_named_color(&value) {
        return Some(color);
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
    if matches!(function, "rgb" | "rgba") {
        let channel = |s: &str| -> Option<u8> {
            Some(byte(if let Some(p) = s.strip_suffix('%') {
                number(p)? * 2.55
            } else {
                number(s)?
            }))
        };
        return Some((channel(args[0])?, channel(args[1])?, channel(args[2])?));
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
            byte((r + m) * 255.0),
            byte((g + m) * 255.0),
            byte((b + m) * 255.0),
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
}
