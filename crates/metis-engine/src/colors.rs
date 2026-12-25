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

/// A translucent colour as it looks over `backdrop`; `None` when it is solid or not a colour.
pub(crate) fn over(value: &str, backdrop: (u8, u8, u8)) -> Option<(u8, u8, u8)> {
    let (color, alpha) = rgba(value).filter(|(_, alpha)| *alpha < 1.0)?;
    let mix = |c: u8, behind: u8| {
        (f32::from(c) * alpha + f32::from(behind) * (1.0 - alpha))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Some((
        mix(color.0, backdrop.0),
        mix(color.1, backdrop.1),
        mix(color.2, backdrop.2),
    ))
}

/// A colour with its alpha channel.
type Rgba = ((u8, u8, u8), f32);

fn rgba(value: &str) -> Option<Rgba> {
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
    let inner = arguments.strip_suffix(')')?;
    match function {
        "light-dark" => return rgba(top_level(inner, ',').first()?),
        "color-mix" => return color_mix(inner),
        "color" => return color_function(inner),
        _ => {}
    }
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
    if matches!(function, "oklab" | "oklch" | "lab" | "lch" | "hwb") {
        return perceptual(function, &args, alpha);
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

/// WCAG contrast ratio between two colours: 1.0 is identical, 21.0 black on white.
pub fn contrast(a: (u8, u8, u8), b: (u8, u8, u8)) -> f32 {
    let luminance = |c: (u8, u8, u8)| {
        let f = |v: u8| decode(f32::from(v) / 255.0);
        0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2)
    };
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// A colour the page validator and the terminal accept cheaply: short values stay as written,
/// long ones (`color-mix(...)`, gradients) become `#rrggbb` so one verbose declaration cannot make
/// a whole page fail validation.
pub fn compact(value: &str) -> String {
    let value = value.trim();
    if value.len() <= 40 {
        return value.to_string();
    }
    match rgba(value) {
        Some(((r, g, b), alpha)) if alpha < 1.0 => {
            format!(
                "#{r:02x}{g:02x}{b:02x}{:02x}",
                ((alpha * 255.0).round() as u8).max(1)
            )
        }
        Some(((r, g, b), _)) => format!("#{r:02x}{g:02x}{b:02x}"),
        None => value.chars().take(40).collect(),
    }
}

/// The first colour in a `background` shorthand, reading parentheses as one token and taking the
/// first colour stop of a gradient (a terminal cell cannot show a gradient, but its first stop is
/// a far better backdrop for the text over it than none).
pub fn first_color(value: &str) -> Option<String> {
    let mut depth = 0usize;
    let mut start = 0;
    let mut tokens = Vec::new();
    for (i, c) in value.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if c.is_whitespace() && depth == 0 => {
                if start < i {
                    tokens.push(&value[start..i]);
                }
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    if start < value.len() {
        tokens.push(&value[start..]);
    }
    for token in tokens {
        if rgb(token).is_some() {
            return Some(compact(token));
        }
        let lower = token.to_ascii_lowercase();
        if lower.contains("gradient(") {
            let inner = &token[token.find('(')? + 1..token.rfind(')')?];
            for stop in top_level(inner, ',') {
                if let Some(found) = first_color(stop) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// Splits on `separator` only outside nested parentheses.
fn top_level(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if c == separator && depth == 0 => {
                parts.push(text[start..i].trim());
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(text[start..].trim());
    parts
}

fn component(text: &str, percent_scale: f32) -> Option<f32> {
    let text = text.trim();
    if text == "none" {
        return Some(0.0);
    }
    let value = match text.strip_suffix('%') {
        Some(p) => p.parse::<f32>().ok()? / 100.0 * percent_scale,
        None => text.trim_end_matches("deg").parse::<f32>().ok()?,
    };
    value.is_finite().then_some(value)
}

fn encode(linear: f32) -> f32 {
    let c = linear.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn decode(encoded: f32) -> f32 {
    if encoded <= 0.040_45 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

fn to_byte(unit: f32) -> u8 {
    (unit * 255.0).round().clamp(0.0, 255.0) as u8
}

fn from_linear(r: f32, g: f32, b: f32) -> (u8, u8, u8) {
    (to_byte(encode(r)), to_byte(encode(g)), to_byte(encode(b)))
}

fn oklab_to_srgb(l: f32, a: f32, b: f32) -> (u8, u8, u8) {
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    from_linear(
        4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3,
        -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_4 * s3,
        -0.004_196_086 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3,
    )
}

fn lab_to_srgb(l: f32, a: f32, b: f32) -> (u8, u8, u8) {
    // CIE Lab (D50) -> XYZ D50 -> Bradford to D65 -> linear sRGB.
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inverse = |t: f32| {
        if t.powi(3) > 0.008_856 {
            t.powi(3)
        } else {
            (116.0 * t - 16.0) / 903.3
        }
    };
    let x = inverse(fx) * 0.964_22;
    let y = if l > 8.0 { fy.powi(3) } else { l / 903.3 };
    let z = inverse(fz) * 0.825_21;
    let (x, y, z) = (
        0.955_576_6 * x - 0.023_039_3 * y + 0.063_163_6 * z,
        -0.028_289_5 * x + 1.009_941_6 * y + 0.021_007_7 * z,
        0.012_298_2 * x - 0.020_483 * y + 1.329_909_8 * z,
    );
    from_linear(
        3.240_97 * x - 1.537_383 * y - 0.498_611 * z,
        -0.969_244 * x + 1.875_968 * y + 0.041_555 * z,
        0.055_630 * x - 0.203_977 * y + 1.056_972 * z,
    )
}

fn perceptual(function: &str, args: &[&str], alpha: f32) -> Option<((u8, u8, u8), f32)> {
    let polar = |c: f32, h: f32| (c * h.to_radians().cos(), c * h.to_radians().sin());
    let color = match function {
        "oklab" => oklab_to_srgb(
            component(args[0], 1.0)?,
            component(args[1], 0.4)?,
            component(args[2], 0.4)?,
        ),
        "oklch" => {
            let (a, b) = polar(component(args[1], 0.4)?, component(args[2], 360.0)?);
            oklab_to_srgb(component(args[0], 1.0)?, a, b)
        }
        "lab" => lab_to_srgb(
            component(args[0], 100.0)?,
            component(args[1], 125.0)?,
            component(args[2], 125.0)?,
        ),
        "lch" => {
            let (a, b) = polar(component(args[1], 150.0)?, component(args[2], 360.0)?);
            lab_to_srgb(component(args[0], 100.0)?, a, b)
        }
        _ => {
            let hue = component(args[0], 360.0)?.rem_euclid(360.0) / 60.0;
            let (mut w, mut k) = (component(args[1], 1.0)?, component(args[2], 1.0)?);
            if w + k >= 1.0 {
                let gray = to_byte(w / (w + k));
                return Some(((gray, gray, gray), alpha));
            }
            w = w.clamp(0.0, 1.0);
            k = k.clamp(0.0, 1.0);
            let x = 1.0 - (hue % 2.0 - 1.0).abs();
            let (r, g, b) = match hue as u8 {
                0 => (1.0, x, 0.0),
                1 => (x, 1.0, 0.0),
                2 => (0.0, 1.0, x),
                3 => (0.0, x, 1.0),
                4 => (x, 0.0, 1.0),
                _ => (1.0, 0.0, x),
            };
            let scale = 1.0 - w - k;
            (
                to_byte(r * scale + w),
                to_byte(g * scale + w),
                to_byte(b * scale + w),
            )
        }
    };
    Some((color, alpha))
}

/// `color(srgb r g b / a)`; wide-gamut and linear spaces are approximated in sRGB.
fn color_function(inner: &str) -> Option<((u8, u8, u8), f32)> {
    let (body, alpha) = match inner.split_once('/') {
        Some((body, alpha)) => (body, component(alpha, 1.0)?.clamp(0.0, 1.0)),
        None => (inner, 1.0),
    };
    let mut words = body.split_whitespace();
    let space = words.next()?;
    let values: Vec<f32> = words.map(|w| component(w, 1.0)).collect::<Option<_>>()?;
    let [r, g, b] = values[..] else {
        return None;
    };
    let color = if space == "srgb-linear" {
        from_linear(r, g, b)
    } else if matches!(
        space,
        "srgb" | "display-p3" | "a98-rgb" | "rec2020" | "prophoto-rgb"
    ) {
        (to_byte(r), to_byte(g), to_byte(b))
    } else {
        return None;
    };
    Some((color, alpha))
}

/// `color-mix(in <space>, a [p%], b [p%])`, mixed with premultiplied alpha. Every
/// interpolation space is approximated by sRGB, which is close enough for cells.
fn color_mix(inner: &str) -> Option<((u8, u8, u8), f32)> {
    let parts = top_level(inner, ',');
    let [space, first, second] = parts[..] else {
        return None;
    };
    if !space.starts_with("in ") {
        return None;
    }
    let operand = |text: &str| -> Option<(Rgba, Option<f32>)> {
        let text = text.trim();
        let (color, percent) = match text.rsplit_once(' ') {
            Some((head, tail)) if tail.ends_with('%') && !tail.contains(')') => (
                head,
                Some(tail.trim_end_matches('%').parse::<f32>().ok()? / 100.0),
            ),
            _ => match text.split_once(' ') {
                Some((head, tail)) if head.ends_with('%') && !head.contains('(') => (
                    tail,
                    Some(head.trim_end_matches('%').parse::<f32>().ok()? / 100.0),
                ),
                _ => (text, None),
            },
        };
        Some((rgba(color)?, percent))
    };
    let ((c1, a1), p1) = operand(first)?;
    let ((c2, a2), p2) = operand(second)?;
    let (mut w1, mut w2) = match (p1, p2) {
        (None, None) => (0.5, 0.5),
        (Some(p), None) => (p, 1.0 - p),
        (None, Some(p)) => (1.0 - p, p),
        (Some(p), Some(q)) => (p, q),
    };
    let total = w1 + w2;
    if total <= 0.0 {
        return None;
    }
    let scale = if total > 1.0 { 1.0 / total } else { 1.0 };
    let multiplier = if total < 1.0 { total } else { 1.0 };
    w1 *= scale;
    w2 *= scale;
    let alpha = (a1 * w1 + a2 * w2) * multiplier;
    if alpha <= 0.0 {
        return None;
    }
    let mix = |x: u8, y: u8| {
        ((f32::from(x) * a1 * w1 + f32::from(y) * a2 * w2) / (a1 * w1 + a2 * w2))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Some(((mix(c1.0, c2.0), mix(c1.1, c2.1), mix(c1.2, c2.2)), alpha))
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

    #[test]
    fn modern_color_functions_resolve() {
        let near = |a: Option<(u8, u8, u8)>, b: (u8, u8, u8)| {
            let a = a.expect("parsed");
            let d = |x: u8, y: u8| (i16::from(x) - i16::from(y)).abs() <= 3;
            assert!(d(a.0, b.0) && d(a.1, b.1) && d(a.2, b.2), "{a:?} vs {b:?}");
        };
        near(rgb("oklch(1 0 0)"), (255, 255, 255));
        near(rgb("oklch(0 0 0)"), (0, 0, 0));
        near(rgb("oklch(0.628 0.2577 29.23)"), (255, 0, 0));
        near(rgb("oklab(0.628 0.2249 0.1258)"), (255, 0, 0));
        near(rgb("lab(54.29 80.8 69.89)"), (255, 0, 0));
        near(rgb("lch(54.29 106.84 40.85)"), (255, 0, 0));
        near(rgb("hwb(120 0% 0%)"), (0, 255, 0));
        near(rgb("hwb(0 100% 100%)"), (128, 128, 128));
        near(rgb("color(srgb 1 0 0)"), (255, 0, 0));
        near(rgb("light-dark(#102030, #fff)"), (16, 32, 48));
        near(rgb("color-mix(in srgb, red, blue)"), (128, 0, 128));
        near(rgb("color-mix(in oklab, #000 25%, #fff)"), (191, 191, 191));
        near(rgb("color-mix(in srgb, red 100%, blue 0%)"), (255, 0, 0));
        near(
            rgb("color-mix(in srgb, rgb(0 0 0 / 50%), white)"),
            (128, 128, 128),
        );
        assert_eq!(rgb("color-mix(in srgb, red)"), None);
        assert_eq!(rgb("oklch(bad 0 0)"), None);
        assert_eq!(rgb("color(unknown 1 0 0)"), None);
    }

    #[test]
    fn contrast_is_the_wcag_ratio() {
        assert!((contrast((0, 0, 0), (255, 255, 255)) - 21.0).abs() < 0.01);
        assert!((contrast((9, 9, 9), (9, 9, 9)) - 1.0).abs() < 0.001);
        assert!(contrast((246, 247, 249), (255, 255, 255)) < 1.2);
    }

    #[test]
    fn long_colors_are_compacted_and_gradients_give_their_first_stop() {
        let long = "color-mix(in oklab, rgb(10 20 30 / 50%) 30%, rgb(200 210 220) 70%)";
        assert!(compact(long).len() <= 40 && compact(long).starts_with('#'));
        assert_eq!(compact("rebeccapurple"), "rebeccapurple");
        assert_eq!(
            first_color("url(x.png) no-repeat #123456 center / cover").as_deref(),
            Some("#123456")
        );
        assert_eq!(
            first_color("linear-gradient(to right, rgb(10 20 30), #fff)").as_deref(),
            Some("rgb(10 20 30)")
        );
        assert_eq!(
            first_color("var(--x) url(a.png) linear-gradient(180deg, transparent, #000)")
                .as_deref(),
            Some("#000")
        );
        assert_eq!(first_color("url(a.png) no-repeat"), None);
    }
}
