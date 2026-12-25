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
    let amount = amount(value)?;
    let (px, em) = if vertical {
        (16.0, 1.0)
    } else {
        (10.0, em_columns)
    };
    let cells = amount.px / px + amount.em * em + amount.ch;
    if amount.percent == 0.0 && !amount.relative {
        return (cells >= 0.0).then(|| Length::Cells(cells.ceil().min(240.0) as usize));
    }
    let percent = amount.percent.round();
    if cells == 0.0 {
        return (percent >= 0.0).then(|| Length::Percent((percent as usize).min(1000)));
    }
    Some(Length::Mixed {
        percent: percent.clamp(-1000.0, 1000.0) as i32,
        cells: if cells < 0.0 {
            cells.floor().max(-240.0)
        } else {
            cells.ceil().min(240.0)
        } as i32,
    })
}

/// A length before it is turned into cells: the sum of its parts in each unit.
#[derive(Clone, Copy, Default)]
struct Amount {
    /// A plain number, which only `*` and `/` accept.
    number: Option<f32>,
    /// Of the container, or of the viewport's width.
    percent: f32,
    /// Written with a percentage, even one of zero.
    relative: bool,
    px: f32,
    em: f32,
    ch: f32,
}
impl Amount {
    fn scaled(self, by: f32) -> Self {
        Self {
            number: self.number.map(|number| number * by),
            percent: self.percent * by,
            relative: self.relative,
            px: self.px * by,
            em: self.em * by,
            ch: self.ch * by,
        }
    }
    fn plus(self, other: Self) -> Option<Self> {
        let number = match (self.number, other.number) {
            (Some(a), Some(b)) => Some(a + b),
            (None, None) => None,
            // `0` is a length as well.
            (Some(0.0), None) | (None, Some(0.0)) => None,
            _ => return None,
        };
        Some(Self {
            number,
            percent: self.percent + other.percent,
            relative: self.relative || other.relative,
            px: self.px + other.px,
            em: self.em + other.em,
            ch: self.ch + other.ch,
        })
    }
    /// The size in pixels, to compare two amounts. A share of a container has none yet.
    fn pixels(&self) -> Option<f32> {
        (!self.relative)
            .then(|| self.px + self.em * 16.0 + self.ch * 10.0 + self.number.unwrap_or(0.0))
    }
    fn finite(self) -> Option<Self> {
        [
            self.number.unwrap_or(0.0),
            self.percent,
            self.px,
            self.em,
            self.ch,
        ]
        .iter()
        .all(|part| part.is_finite())
        .then_some(self)
    }
}
/// The value in pixels, math included, where that does not depend on another box.
pub(super) fn fixed_pixels(value: &str) -> Option<f32> {
    amount(value)?.pixels()
}
/// Reads a length, a percentage or a math function. Unitless numbers other than zero are not
/// lengths, and neither are units a terminal has no measure for (`vh`).
fn amount(value: &str) -> Option<Amount> {
    let value = value.trim();
    let result = if value.ends_with(')') {
        // Long enough for generated stylesheets, short enough to never matter.
        if value.len() > 512 {
            return None;
        }
        let mut math = Math {
            rest: value,
            depth: 0,
        };
        let result = math.operand()?;
        math.rest.trim().is_empty().then_some(result)?
    } else {
        unit(value)?
    };
    result.number.is_none_or(|n| n == 0.0).then_some(result)
}
fn unit(value: &str) -> Option<Amount> {
    let end = value
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))
        .unwrap_or(value.len());
    // `1e3px` is a number with an exponent; `1em` is not.
    let end = match value.as_bytes().get(end..) {
        Some([b'e' | b'E', sign, rest @ ..])
            if sign.is_ascii_digit()
                || matches!(sign, b'-' | b'+') && rest.first().is_some_and(u8::is_ascii_digit) =>
        {
            let from = end + 2;
            value[from..]
                .find(|c: char| !c.is_ascii_digit())
                .map_or(value.len(), |more| from + more)
        }
        _ => end,
    };
    let number = value[..end].parse::<f32>().ok()?;
    let mut amount = Amount::default();
    match value[end..].to_ascii_lowercase().as_str() {
        "" => amount.number = Some(number),
        "%" | "vw" | "dvw" | "svw" | "lvw" | "vi" => {
            amount.percent = number;
            amount.relative = true;
        }
        "px" => amount.px = number,
        "pt" => amount.px = number * 4.0 / 3.0,
        "rem" | "em" => amount.em = number,
        "ch" => amount.ch = number,
        _ => return None,
    }
    amount.finite()
}
/// `calc()`, `min()`, `max()` and `clamp()`, nested in any way.
struct Math<'a> {
    rest: &'a str,
    depth: usize,
}
impl Math<'_> {
    fn take(&mut self, symbol: char) -> bool {
        let rest = self.rest.trim_start();
        match rest.strip_prefix(symbol) {
            Some(after) => {
                self.rest = after;
                true
            }
            None => false,
        }
    }
    fn sum(&mut self) -> Option<Amount> {
        let mut total = self.product()?;
        loop {
            if self.take('+') {
                total = total.plus(self.product()?)?;
            } else if self.take('-') {
                total = total.plus(self.product()?.scaled(-1.0))?;
            } else {
                return total.finite();
            }
        }
    }
    fn product(&mut self) -> Option<Amount> {
        let mut total = self.operand()?;
        loop {
            if self.take('*') {
                let by = self.operand()?;
                total = match (total.number, by.number) {
                    (_, Some(number)) => total.scaled(number),
                    (Some(number), None) => by.scaled(number),
                    (None, None) => return None,
                };
            } else if self.take('/') {
                let by = self.operand()?.number.filter(|number| *number != 0.0)?;
                total = total.scaled(1.0 / by);
            } else {
                return Some(total);
            }
        }
    }
    fn operand(&mut self) -> Option<Amount> {
        self.rest = self.rest.trim_start();
        let name = self
            .rest
            .find(|c: char| !(c.is_ascii_alphabetic() || c == '-'))
            .unwrap_or(self.rest.len());
        if self.rest[name..].starts_with('(') {
            let function = self.rest[..name].to_ascii_lowercase();
            self.rest = &self.rest[name + 1..];
            self.depth += 1;
            if self.depth > 16 {
                return None;
            }
            let mut arguments = vec![self.sum()?];
            while self.take(',') {
                arguments.push(self.sum()?);
            }
            self.depth -= 1;
            if !self.take(')') {
                return None;
            }
            return apply(&function, &arguments);
        }
        // A sign belongs to the number it starts; anywhere else it ends it.
        let signed = usize::from(self.rest.starts_with(['-', '+']));
        let mut end = signed;
        let bytes = self.rest.as_bytes();
        while let Some(byte) = bytes.get(end) {
            let exponent = matches!(byte, b'-' | b'+')
                && matches!(bytes.get(end - 1), Some(b'e' | b'E'))
                && bytes.get(end + 1).is_some_and(u8::is_ascii_digit);
            if !(byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'%') || exponent) {
                break;
            }
            end += 1;
        }
        let (token, rest) = self.rest.split_at(end);
        self.rest = rest;
        unit(token)
    }
}
fn apply(function: &str, arguments: &[Amount]) -> Option<Amount> {
    // A share of the container cannot be compared with a fixed size here. A page writes
    // `min(100%, 40rem)` for a size that never overflows, which boxes do not do anyway.
    let choose = |arguments: &[Amount], largest: bool| -> Option<Amount> {
        let (fixed, shares): (Vec<Amount>, Vec<Amount>) =
            arguments.iter().partition(|a| !a.relative);
        let pick = |list: &[Amount], measure: fn(&Amount) -> Option<f32>| {
            let order = |a: &&Amount, b: &&Amount| {
                measure(a)
                    .partial_cmp(&measure(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            };
            if largest {
                list.iter().max_by(order).copied()
            } else {
                list.iter().min_by(order).copied()
            }
        };
        let share: fn(&Amount) -> Option<f32> = |amount| Some(amount.percent);
        if largest {
            pick(&shares, share).or_else(|| pick(&fixed, Amount::pixels))
        } else {
            pick(&fixed, Amount::pixels).or_else(|| pick(&shares, share))
        }
    };
    match (function, arguments) {
        ("" | "calc", [only]) => Some(*only),
        ("min", list) => choose(list, false),
        ("max", list) => choose(list, true),
        ("clamp", [low, middle, high]) => {
            if middle.relative || low.relative || high.relative {
                return Some(*middle);
            }
            choose(&[*low, choose(&[*middle, *high], false)?], true)
        }
        _ => None,
    }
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
        let amount = amount(value)?;
        if amount.relative {
            return None;
        }
        // One em is one row of text; a half-em gap is not worth a blank row.
        let rows = amount.px / 24.0 + amount.em * 0.7 + amount.ch;
        return (rows >= 0.0).then(|| (rows.round() as usize).min(cap));
    }
    match length(value, false)? {
        Length::Cells(n) => Some(n.min(120)),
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
    let tokens = border_words(value);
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
/// Most columns one grid may name.
const MAX_TRACKS: usize = 24;
pub(super) fn tracks(value: &str) -> Option<Vec<Track>> {
    let value = value.trim();
    if let Some((count, track)) = repeated(value) {
        if matches!(count, "auto-fit" | "auto-fill") {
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
    }
    let mut names = Vec::new();
    track_list(value, &mut names)?;
    let shares: Vec<Option<f32>> = names
        .iter()
        .map(|name| name.strip_suffix("fr").and_then(|share| share.parse().ok()))
        .collect();
    let fractional = shares.iter().flatten().any(|share| share.fract() != 0.0);
    let flexible = shares.iter().any(Option::is_some);
    let mut result = Vec::new();
    for (name, share) in names.iter().zip(shares) {
        result.push(if let Some(share) = share {
            // Whole numbers are weights as they are; `1.5fr 1fr` becomes 15 to 10.
            let share = if fractional { share * 10.0 } else { share };
            if !share.is_finite() || share < 0.0 {
                return None;
            }
            Track::Fraction((share.round() as usize).clamp(1, 1000))
        } else if *name == "min-content" {
            Track::Content
        } else if *name == "max-content"
            || name.starts_with("fit-content(")
            || *name == "auto" && flexible
        {
            Track::Fit
        } else if *name == "auto" {
            // With no `fr` track beside it, it stretches into what is left over.
            Track::Fraction(1)
        } else {
            Track::Fixed(box_length(name)?)
        });
    }
    (!result.is_empty()).then_some(result)
}
/// The count and the tracks of a value that is one `repeat()`.
fn repeated(value: &str) -> Option<(&str, &str)> {
    let (count, track) = value
        .strip_prefix("repeat(")?
        .strip_suffix(')')?
        .split_once(',')?;
    Some((count.trim(), track))
}
/// The size of every column in a list, with `repeat()` written out. Lines with names place the
/// items by them, which is not supported: such a grid keeps the order of the document.
fn track_list<'a>(value: &'a str, names: &mut Vec<&'a str>) -> Option<()> {
    if value.contains('[') {
        return None;
    }
    for part in border_words(value) {
        if names.len() >= MAX_TRACKS {
            break;
        }
        if let Some((count, tracks)) = repeated(part) {
            let count = count.parse::<usize>().ok()?.clamp(1, MAX_TRACKS);
            let mut once = Vec::new();
            track_list(tracks, &mut once)?;
            let room = MAX_TRACKS - names.len();
            names.extend(
                once.iter()
                    .copied()
                    .cycle()
                    .take((once.len() * count).min(room)),
            );
            continue;
        }
        names.push(
            match part
                .strip_prefix("minmax(")
                .and_then(|s| s.strip_suffix(')'))
            {
                Some(inner) => {
                    let split = split_argument(inner)?;
                    split.trim()
                }
                None => part,
            },
        );
    }
    Some(())
}
/// The second of two arguments, either of which may be a function.
fn split_argument(arguments: &str) -> Option<&str> {
    let mut depth = 0usize;
    arguments.char_indices().find_map(|(index, c)| {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return Some(&arguments[index + 1..]),
            _ => {}
        }
        None
    })
}
