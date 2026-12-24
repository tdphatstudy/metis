use super::*;

/// Text with no resolved color must stay legible on its own background
/// instead of inheriting the terminal's default foreground (often white).
pub(super) fn readable_on(background: Color) -> Color {
    let Color::Rgb(r, g, b) = background else {
        return Color::Black;
    };
    let luma = 299 * r as u32 + 587 * g as u32 + 114 * b as u32;
    if luma >= 128_000 {
        Color::Rgb(0, 0, 0)
    } else {
        Color::Rgb(255, 255, 255)
    }
}
/// Page text and backdrop. A page that sets text colors but no background relies
/// on the web's white default; on a dark terminal its dark text would vanish. A
/// page without any colors keeps the terminal's own.
pub(super) fn canvas_colors(page: &Page) -> (Option<Color>, Option<Color>) {
    let text = color(&page.canvas.color);
    let background = color(&page.canvas.background).or_else(|| {
        // Only pages from the web: Metis's own home page has no address.
        (!page.url.is_empty()
            && (text.is_some() || page.runs.iter().any(|run| run.style.color.is_some())))
        .then_some(Color::Rgb(255, 255, 255))
    });
    (text.or_else(|| background.map(readable_on)), background)
}
pub(super) fn color(value: &Option<String>) -> Option<Color> {
    let (r, g, b) = metis_engine::colors::rgb(value.as_deref()?)?;
    Some(Color::Rgb(r, g, b))
}
pub(super) fn visible_lines<'a>(
    page: &'a Page,
    start: usize,
    height: usize,
    depth: crate::terminal::Depth,
    focus: Option<(usize, usize, usize)>,
    find: &str,
) -> Vec<Line<'a>> {
    // Link numbers are Metis's own; drawn dim so they are not read as the page's footnotes.
    let first_link = page
        .links
        .partition_point(|link| link.line + view::MARKER_SLACK < start);
    let numbers: Vec<(usize, usize, usize)> = (first_link..page.links.len())
        .take_while(|&index| page.links[index].line < start + height)
        .filter_map(|index| {
            let (line, from, _) = view::marker(page, index)?;
            let close = page.lines[line][from..].find(']')?;
            Some((line, from, from + close + 1))
        })
        .collect();
    page.lines
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(index, text)| {
            let mut segments: Vec<(usize, usize, Style)> = Vec::new();
            let mut offset = 0;
            let first = page.runs.partition_point(|r| r.line < index);
            for run in page.runs[first..].iter().take_while(|r| r.line == index) {
                if offset < run.start {
                    segments.push((offset, run.start, Style::default()));
                }
                let mut style = Style::default();
                let run_fg = color(&run.style.color)
                    .or_else(|| color(&run.style.background).map(readable_on));
                if let Some(c) = run_fg.and_then(|c| depth.color(c)) {
                    style = style.fg(c);
                }
                if let Some(c) = color(&run.style.background).and_then(|c| depth.color(c)) {
                    style = style.bg(c);
                }
                for (on, modifier) in [
                    (run.style.bold, Modifier::BOLD),
                    (run.style.italic, Modifier::ITALIC),
                    (run.style.underline, Modifier::UNDERLINED),
                    (run.style.strike, Modifier::CROSSED_OUT),
                ] {
                    if on {
                        style = style.add_modifier(modifier);
                    }
                }
                segments.push((run.start, run.end, style));
                offset = run.end;
            }
            if offset < text.len() {
                segments.push((offset, text.len(), Style::default()));
            }
            for &(line, from, to) in &numbers {
                if line == index {
                    segments = split(segments, from, to, |style| {
                        style.add_modifier(Modifier::DIM)
                    });
                }
            }
            // Search matches get a highlight, then the selected link is drawn in reverse video.
            // Both override whatever colors the page gave the text.
            let found = if find.is_empty() {
                Vec::new()
            } else {
                search::matches(text, find)
            };
            let ranges = found.into_iter().map(|(from, to)| (from, to, true)).chain(
                focus
                    .filter(|(line, ..)| *line == index)
                    .map(|(_, from, to)| (from, to, false)),
            );
            for (from, to, is_match) in ranges {
                segments = split(segments, from, to, |style| {
                    // The number under the focus or a match is shown at full strength.
                    let style = style.remove_modifier(Modifier::DIM);
                    if !is_match {
                        style.add_modifier(Modifier::REVERSED)
                    } else if depth == crate::terminal::Depth::Mono {
                        style.add_modifier(Modifier::UNDERLINED | Modifier::BOLD)
                    } else {
                        style.fg(Color::Black).bg(Color::Yellow)
                    }
                });
            }
            Line::from(
                segments
                    .into_iter()
                    .map(|(a, b, style)| Span::styled(&text[a..b], style))
                    .collect::<Vec<_>>(),
            )
        })
        .collect()
}

/// Restyle the bytes `from..to` of a row, cutting the segments that cross either end.
fn split(
    segments: Vec<(usize, usize, Style)>,
    from: usize,
    to: usize,
    mark: impl Fn(Style) -> Style,
) -> Vec<(usize, usize, Style)> {
    segments
        .into_iter()
        .flat_map(|(a, b, style)| {
            if b <= from || a >= to {
                return vec![(a, b, style)];
            }
            let mut parts = Vec::with_capacity(3);
            if a < from {
                parts.push((a, from, style));
            }
            parts.push((a.max(from), b.min(to), mark(style)));
            if b > to {
                parts.push((to, b, style));
            }
            parts
        })
        .collect()
}
