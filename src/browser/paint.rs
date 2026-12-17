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
                if run.style.bold {
                    style = style.add_modifier(Modifier::BOLD);
                }
                segments.push((run.start, run.end, style));
                offset = run.end;
            }
            if offset < text.len() {
                segments.push((offset, text.len(), Style::default()));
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
                segments = segments
                    .into_iter()
                    .flat_map(|(a, b, style)| {
                        if b <= from || a >= to {
                            return vec![(a, b, style)];
                        }
                        let mark = |style: Style| {
                            if !is_match {
                                style.add_modifier(Modifier::REVERSED)
                            } else if depth == crate::terminal::Depth::Mono {
                                style.add_modifier(Modifier::UNDERLINED | Modifier::BOLD)
                            } else {
                                style.fg(Color::Black).bg(Color::Yellow)
                            }
                        };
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
                    .collect();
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
