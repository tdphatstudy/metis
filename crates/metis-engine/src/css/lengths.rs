use super::*;

pub(super) fn length(value: &str, vertical: bool) -> Option<Length> {
    length_with(value, vertical, 1.0)
}
/// Like `length`, for the sizes of boxes and tracks: there an em is the 1.6 columns that a 16px
/// em measures against the 10px columns `px` uses, so `20rem` and `320px` agree. Spacing
/// (padding, margins, gaps) keeps an em as one column, since width is the scarce resource.
pub(super) fn box_length(value: &str) -> Option<Length> {
    length_with(value, false, 1.6)
}
pub(super) fn length_with(value: &str, vertical: bool, em_columns: f32) -> Option<Length> {
    let value = value.trim();
    if value == "0" {
        return Some(Length::Cells(0));
    }
    if let Some(inner) = value
        .strip_prefix("calc(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return calc(inner, vertical);
    }
    if let Some(p) = value.strip_suffix('%') {
        let n = p.parse::<f32>().ok()?;
        if !n.is_finite() || n < 0.0 {
            return None;
        }
        return Some(Length::Percent((n.round() as usize).min(1000)));
    }
    if let Some(number) = value.strip_suffix("vw") {
        let n = number.parse::<f32>().ok()?;
        if !n.is_finite() || n < 0.0 {
            return None;
        }
        return Some(Length::Percent((n.round() as usize).min(1000)));
    }
    for (suffix, scale) in [
        ("px", if vertical { 16.0 } else { 10.0 }),
        ("rem", if vertical { 1.0 } else { 1.0 / em_columns }),
        ("em", if vertical { 1.0 } else { 1.0 / em_columns }),
        ("ch", 1.0),
    ] {
        if let Some(number) = value.strip_suffix(suffix) {
            let n = number.parse::<f32>().ok()?;
            if !n.is_finite() || n < 0.0 {
                return None;
            }
            return Some(Length::Cells((n / scale).ceil().min(240.0) as usize));
        }
    }
    None
}
/// Sums percentage (or viewport-width) and absolute terms joined by `+` or `-`.
pub(super) fn calc(expression: &str, vertical: bool) -> Option<Length> {
    let mut percent = 0i32;
    let mut cells = 0i32;
    let mut sign = 1i32;
    let mut terms = 0;
    for token in expression.split_whitespace() {
        match token {
            "+" => sign = 1,
            "-" => sign = -1,
            term => {
                match length(term, vertical)? {
                    Length::Percent(p) => percent += sign * p as i32,
                    Length::Cells(n) => cells += sign * n as i32,
                    Length::Mixed { .. } => return None,
                }
                sign = 1;
                terms += 1;
            }
        }
        if terms > 8 {
            return None;
        }
    }
    (terms > 0).then_some(Length::Mixed { percent, cells })
}
/// Most blank rows one margin, padding or height may add. Past a few rows a
/// terminal page is just scrolling through nothing.
pub(super) const VERTICAL_SPACING_CAP: usize = 3;
pub(super) fn spacing(value: &str, vertical: bool) -> Option<usize> {
    spacing_capped(value, vertical, VERTICAL_SPACING_CAP)
}
/// Like `spacing` with an explicit row cap: a box height may be taller than a gutter.
pub(super) fn spacing_capped(value: &str, vertical: bool, cap: usize) -> Option<usize> {
    // A terminal row is two to three times a pixel line, so rounding up would
    // inflate every 16px gutter to two blank rows; round to the nearest row.
    if vertical {
        let trimmed = value.trim();
        if let Some(em) = trimmed
            .strip_suffix("rem")
            .or_else(|| trimmed.strip_suffix("em"))
        {
            let n = em
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0)?;
            // One em is one row of text; a half-em gap is not worth a blank row.
            return Some(((n * 0.7).round() as usize).min(cap));
        }
        if let Some(px) = value.trim().strip_suffix("px") {
            let n = px
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.0)?;
            return Some(((n / 24.0).round() as usize).min(cap));
        }
    }
    match length(value, vertical)? {
        Length::Cells(n) => Some(n.min(if vertical { cap } else { 120 })),
        _ => None,
    }
}
/// The `flex` shorthand as its grow, shrink and basis longhands.
pub(super) fn flex_parts(value: &str) -> Option<[String; 3]> {
    let parts = |grow: &str, shrink: &str, basis: &str| {
        Some([grow.to_owned(), shrink.to_owned(), basis.to_owned()])
    };
    match value.trim() {
        "none" => return parts("0", "0", "auto"),
        "auto" => return parts("1", "1", "auto"),
        "initial" => return parts("0", "1", "auto"),
        _ => {}
    }
    let tokens: Vec<&str> = value.split_whitespace().collect();
    let number = |token: &&&str| {
        token
            .parse::<f32>()
            .is_ok_and(|n| n.is_finite() && n >= 0.0)
    };
    // Omitted `flex-grow` and `flex-shrink` default to 1 in the shorthand, so a
    // lone `flex: 300px` is `1 1 300px`.
    let grow = tokens.first().filter(number);
    let shrink = tokens
        .get(1)
        .filter(|token| grow.is_some() && number(token));
    let used = usize::from(grow.is_some()) + usize::from(shrink.is_some());
    let basis = match tokens.get(used) {
        Some(token) if matches!(*token, "auto" | "content") => "auto",
        Some(token) => {
            box_length(token)?;
            token
        }
        // A bare number leaves a zero basis, as in `flex: 1`.
        None => "0px",
    };
    if tokens.is_empty() || tokens.len() > used + 1 {
        return None;
    }
    parts(grow.unwrap_or(&"1"), shrink.unwrap_or(&"1"), basis)
}
pub(super) fn tracks(value: &str) -> Option<Vec<Track>> {
    let value = value.trim();
    if let Some(arguments) = value
        .strip_prefix("repeat(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let (count, track) = arguments.split_once(',')?;
        if matches!(count.trim(), "auto-fit" | "auto-fill") {
            let track = track.trim();
            let minimum = match track
                .strip_prefix("minmax(")
                .and_then(|s| s.strip_suffix(')'))
            {
                Some(inner) => inner.split_once(',')?.0.trim(),
                None => track,
            };
            return Some(vec![Track::Auto(box_length(minimum)?)]);
        }
        let count = count.trim().parse::<usize>().ok()?.clamp(1, 16);
        let parsed = tracks(track)?;
        if parsed.iter().any(|t| matches!(t, Track::Auto(_))) {
            return None;
        }
        return Some(parsed.into_iter().cycle().take(count).collect());
    }
    let mut result = Vec::new();
    let mut nesting = 0usize;
    let mut start = 0;
    let mut parts = Vec::new();
    for (i, c) in value.char_indices() {
        if c == '(' {
            nesting += 1;
        }
        if c == ')' {
            nesting = nesting.saturating_sub(1);
        }
        if c.is_whitespace() && nesting == 0 {
            if start < i {
                parts.push(&value[start..i]);
            }
            start = i + c.len_utf8();
        }
    }
    if start < value.len() {
        parts.push(&value[start..]);
    }
    for mut part in parts.into_iter().take(16) {
        if let Some(inner) = part
            .strip_prefix("minmax(")
            .and_then(|s| s.strip_suffix(')'))
        {
            part = inner.split_once(',')?.1.trim();
        }
        result.push(if let Some(fraction) = part.strip_suffix("fr") {
            Track::Fraction(fraction.parse::<usize>().ok()?.clamp(1, 100))
        } else if matches!(part, "min-content" | "max-content") {
            Track::Content
        } else if part == "auto" {
            Track::Fraction(1)
        } else {
            Track::Fixed(box_length(part)?)
        });
    }
    (!result.is_empty()).then_some(result)
}
