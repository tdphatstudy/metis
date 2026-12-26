use super::*;

/// Text drawn over an image or gradient (hero banners, photo cards) keeps its designed colour, but
/// a terminal shows no image behind it, so light text lands on the light page and vanishes. Where
/// the colour has almost no contrast against the backdrop the terminal will really show, drop it
/// so the presentation layer picks a readable one.
pub(super) fn drop_invisible_text_colors(page: &mut Page) {
    // Over the bare page only invisible text is dropped (an author may pick a pale colour on
    // purpose); over an explicit backdrop, which is often an image placeholder, a stricter bar.
    const ON_PAGE: f32 = 1.2;
    const ON_BACKDROP: f32 = 2.0;
    let canvas = page
        .canvas
        .background
        .as_deref()
        .and_then(crate::colors::rgb)
        .unwrap_or((255, 255, 255));
    for run in &mut page.runs {
        let Some(fg) = run.style.color.as_deref().and_then(crate::colors::rgb) else {
            continue;
        };
        let backdrop = run.style.background.as_deref().and_then(crate::colors::rgb);
        let minimum = if backdrop.is_some() {
            ON_BACKDROP
        } else {
            ON_PAGE
        };
        if crate::colors::contrast(fg, backdrop.unwrap_or(canvas)) < minimum {
            run.style.color = None;
        }
    }
}
/// Mixes translucent colours with what is painted under them. The boxes come in paint order.
/// Without this a faint grey over a white page had to be guessed, and came out black.
pub(super) fn flatten_colors(page: &mut Page) {
    use unicode_width::UnicodeWidthStr;
    // Each lookup reads the boxes below; past the bound the terminal's guess has to do.
    let mut steps = 0;
    let canvas = (page.canvas.background.as_deref())
        .and_then(|color| crate::colors::over(color, (255, 255, 255)).or(crate::colors::rgb(color)))
        .unwrap_or((255, 255, 255));
    let hex = |(r, g, b): (u8, u8, u8)| format!("#{r:02x}{g:02x}{b:02x}");
    let mut under = |boxes: &[Background], line: usize, column: usize| {
        steps += boxes.len();
        if steps > MAX_PAINT_STEPS {
            return None;
        }
        let below = boxes.iter().rposition(|paint| {
            (paint.line..paint.line + paint.height).contains(&line)
                && (paint.column..paint.column + paint.width).contains(&column)
        });
        match below {
            Some(index) => crate::colors::rgb(&boxes[index].color).map(|color| (color, below)),
            None => Some((canvas, None)),
        }
    };
    let stated: Vec<String> = (page.backgrounds.iter())
        .map(|paint| paint.color.clone())
        .collect();
    for index in 0..page.backgrounds.len() {
        let (below, rest) = page.backgrounds.split_at_mut(index);
        let paint = &mut rest[0];
        if crate::colors::over(&paint.color, canvas).is_some() {
            let middle = paint.column + paint.width / 2;
            if let Some((backdrop, _)) = under(below, paint.line, middle) {
                paint.color = crate::colors::over(&paint.color, backdrop)
                    .map_or_else(|| paint.color.clone(), hex);
            }
        }
    }
    for run in &mut page.runs {
        let clear = |color: &Option<String>| {
            (color.as_deref()).is_some_and(|color| crate::colors::over(color, canvas).is_some())
        };
        if !clear(&run.style.color) && !clear(&run.style.background) {
            continue;
        }
        let column = page.lines[run.line][..run.start].width();
        let Some((mut backdrop, below)) = under(&page.backgrounds, run.line, column) else {
            continue;
        };
        if let Some(background) = &mut run.style.background {
            // The words of a box name its colour too, which is painted once.
            let own = below.is_some_and(|index| {
                crate::colors::over(background, canvas).is_some() && stated[index] == *background
            });
            if own {
                *background = hex(backdrop);
            } else if let Some(mixed) = crate::colors::over(background, backdrop) {
                *background = hex(mixed);
            }
            backdrop = crate::colors::rgb(background).unwrap_or(backdrop);
        }
        if let Some(color) = &mut run.style.color {
            if let Some(mixed) = crate::colors::over(color, backdrop) {
                *color = hex(mixed);
            }
        }
    }
}
/// Boxes read to find what lies under other boxes, per page.
const MAX_PAINT_STEPS: usize = 4_000_000;
/// Stands in an empty row of preformatted text, where the row is part of the text (code, a poem)
/// and not spacing. It never leaves the engine.
pub(super) const KEPT_ROW: char = '\u{200a}';
/// Leaves one empty row where a page has several. In pixels a gap of three rows is ordinary
/// spacing or a box taller than its text; in a terminal it is a tenth of the screen. Rows of
/// preformatted text stay, and so does every row something is drawn on or points at. A filled
/// or framed box shrinks with the gap inside it and keeps its edges.
pub(super) fn compact_blank_runs(page: &mut Page) {
    let count = page.lines.len();
    let mut pinned = vec![false; count + 1];
    let mut pin = |line: usize| {
        if let Some(slot) = pinned.get_mut(line) {
            *slot = true;
        }
    };
    for link in &page.links {
        pin(link.line);
    }
    for image in &page.images {
        (image.line..image.line + image.height.max(1)).for_each(&mut pin);
    }
    for video in &page.videos {
        (video.line..video.line + video.height.max(1)).for_each(&mut pin);
    }
    for layer in &page.layers {
        pin(layer.line);
    }
    if let Some(popup) = &page.popup {
        pin(popup.line);
    }
    // Rows with text before each row, to tell a filled box with text from a bar or a swatch.
    let mut texts = vec![0usize; count + 1];
    for (row, line) in page.lines.iter().enumerate() {
        texts[row + 1] = texts[row] + usize::from(!line.trim().is_empty());
    }
    // An empty box is worth a row only where its colour shows against what is under it.
    let canvas = (page.canvas.background.as_deref())
        .and_then(crate::colors::rgb)
        .or_else(|| {
            // As the terminal draws it: white once the page names any text colour.
            let coloured = page.canvas.color.is_some()
                || page.runs.iter().any(|run| run.style.color.is_some());
            coloured.then_some((255, 255, 255))
        });
    let mut steps = 0;
    for (index, paint) in page.backgrounds.iter().enumerate() {
        let end = (paint.line + paint.height).min(count);
        if texts[end] != texts[paint.line.min(end)] {
            continue;
        }
        // Past the bound every empty box is kept, as if it showed.
        steps += index;
        let middle = paint.column + paint.width / 2;
        let under = (steps <= MAX_PAINT_STEPS)
            .then(|| {
                (page.backgrounds[..index].iter().rev())
                    .find(|below| {
                        (below.line..below.line + below.height).contains(&paint.line)
                            && (below.column..below.column + below.width).contains(&middle)
                    })
                    .map_or(canvas, |below| crate::colors::rgb(&below.color))
            })
            .flatten();
        if under.is_none() || under != crate::colors::rgb(&paint.color) {
            pin(paint.line);
        }
    }
    for border in &page.borders {
        let [top, _, bottom, _] = border.sides.each_ref().map(|side| side.cells());
        let end = border.line + border.height;
        (border.line..border.line + top.max(1)).for_each(&mut pin);
        (end.saturating_sub(bottom.max(1))..end).for_each(&mut pin);
    }
    if let Some(dock) = page.dock {
        pin(dock);
    }
    for (row, line) in page.lines.iter().enumerate() {
        if line.contains(KEPT_ROW) && line.trim().is_empty() {
            pin(row);
        }
    }
    let mut keep = vec![true; count];
    let mut start = 0;
    while start < count {
        if !page.lines[start].trim().is_empty() || pinned[start] {
            start += 1;
            continue;
        }
        let mut end = start;
        while end < count && page.lines[end].trim().is_empty() && !pinned[end] {
            end += 1;
        }
        // Of the space around the top edge of a filled box, the row inside it is worth more.
        let edge = |row: usize| start < row && row < end;
        let opens = page.backgrounds.iter().any(|paint| edge(paint.line))
            && !page
                .backgrounds
                .iter()
                .any(|paint| edge(paint.line + paint.height));
        let kept = if opens { end - 1 } else { start };
        for (row, slot) in keep.iter_mut().enumerate().take(end).skip(start) {
            *slot = row == kept;
        }
        start = end;
    }
    // What is left of a style on an empty row is the colour of its spaces.
    let lines = &page.lines;
    page.runs
        .retain(|run| keep[run.line] && !lines[run.line].trim().is_empty());
    drop_rows(page, &keep);
    for line in &mut page.lines {
        if line.contains(KEPT_ROW) && line.trim().is_empty() {
            line.retain(|c| c != KEPT_ROW);
        }
    }
}
/// A list marker with nothing after it (an item holding only an icon or a hidden control)
/// tells the reader nothing. One whose content starts on the next row stays.
pub(super) fn drop_empty_bullets(page: &mut Page) {
    let count = page.lines.len();
    let mut keep = vec![true; count];
    for row in (0..count).rev() {
        if page.lines[row].trim() != "•" {
            continue;
        }
        let content_follows = page
            .lines
            .get(row + 1)
            .is_some_and(|next| keep[row + 1] && !next.trim().is_empty());
        let covers = |line: usize, height: usize| (line..line + height.max(1)).contains(&row);
        let used = page.links.iter().any(|l| l.line == row)
            || page.images.iter().any(|i| covers(i.line, i.height))
            || page.videos.iter().any(|v| covers(v.line, v.height))
            || page.borders.iter().any(|b| covers(b.line, b.height))
            || page.backgrounds.iter().any(|b| covers(b.line, b.height));
        keep[row] = content_follows || used;
    }
    page.runs
        .retain(|run| keep.get(run.line).copied().unwrap_or(true));
    drop_rows(page, &keep);
}
/// The bullet or number of a list item.
fn list_marker(token: &str) -> bool {
    token == "•"
        || token.strip_suffix('.').is_some_and(|number| {
            (1..=5).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit())
        })
}
pub(super) fn action_marker(token: &str) -> bool {
    token
        .strip_suffix(['+', '-'])
        .unwrap_or(token)
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A link marker (`[41]`, optionally behind a bullet) that sits alone on a row while its label
/// starts on the next one (a grid or flex link whose first track is empty) joins that label.
pub(super) fn join_stranded_markers(page: &mut Page) {
    let count = page.lines.len();
    let mut keep = vec![true; count];
    let marker = |line: &str| {
        let mut words = line.split_whitespace().peekable();
        words.next_if(|word| list_marker(word));
        words.next().is_some_and(action_marker) && words.next().is_none()
    };
    let column_bound = |page: &Page, line: usize| {
        let within = |from: usize, height: usize| (from..from + height.max(1)).contains(&line);
        page.videos.iter().any(|v| within(v.line, v.height))
            || page
                .images
                .iter()
                .any(|i| i.height > 0 && within(i.line, i.height))
            || page.layers.iter().any(|l| within(l.line, l.height))
            || page
                .borders
                .iter()
                .any(|b| (b.line..b.line + b.height.max(1)).contains(&line))
    };
    for row in 0..count.saturating_sub(1) {
        if !marker(&page.lines[row]) {
            continue;
        }
        // The label may start a few empty rows down (a card whose first block is an icon).
        let pinned = |page: &Page, line: usize| {
            page.links.iter().any(|l| l.line == line)
                || page.images.iter().any(|i| i.line == line)
                || page.runs.iter().any(|r| r.line == line)
                || column_bound(page, line)
        };
        let mut target = row + 1;
        while target < count.min(row + 9)
            && page.lines[target].trim().is_empty()
            && !pinned(page, target)
        {
            target += 1;
        }
        if target >= count || page.lines[target].trim().is_empty() {
            continue;
        }
        if page.links.iter().filter(|l| l.line == row).count() != 1
            || page.images.iter().any(|i| i.line == target)
            || column_bound(page, row)
            || column_bound(page, target)
        {
            continue;
        }
        let row_next = target;
        let head = page.lines[row].trim().to_owned();
        let next = page.lines[row_next].clone();
        let lead = next.len() - next.trim_start().len();
        let tail = next.trim_start();
        page.lines[row_next] = format!("{head} {tail}");
        // The label moved right of where the marker used to leave it; keep its colours aligned.
        let new_lead = head.len() + 1; // style runs are byte offsets
        let chars_before = lead;
        let remap = |column: usize| {
            if column >= chars_before {
                column - chars_before + new_lead
            } else {
                column.min(new_lead)
            }
        };
        for run in page.runs.iter_mut().filter(|r| r.line == row_next) {
            // The marker now owns the columns before the label.
            run.start = remap(run.start).max(new_lead);
            run.end = remap(run.end);
        }
        let head_lead = page.lines[row].chars().take_while(|c| *c == ' ').count();
        for run in page.runs.iter_mut().filter(|r| r.line == row) {
            run.start = run.start.saturating_sub(head_lead);
            run.end = run.end.saturating_sub(head_lead).min(head.len());
            run.line = row_next;
        }
        for image in page.images.iter_mut().filter(|i| i.line == row) {
            image.line = row_next;
        }
        for link in page.links.iter_mut().filter(|l| l.line == row) {
            link.line = row_next;
        }
        keep[row] = false;
    }
    // A run that only covered the indentation the marker now occupies collapses to nothing.
    page.runs.retain(|run| run.start < run.end);
    page.runs.sort_by_key(|run| (run.line, run.start));
    drop_rows(page, &keep);
}
pub(super) fn drop_rows(page: &mut Page, keep: &[bool]) {
    let count = page.lines.len();
    if keep.iter().all(|k| *k) {
        return;
    }
    // kept_before[i]: how many rows before row i survive.
    let mut kept_before = Vec::with_capacity(count + 1);
    let mut total = 0;
    for &k in keep {
        kept_before.push(total);
        total += usize::from(k);
    }
    kept_before.push(total);
    let at = |line: usize| kept_before[line.min(count)];
    let mut index = 0;
    page.lines.retain(|_| {
        index += 1;
        keep[index - 1]
    });
    for row in &mut page.headings {
        *row = at(*row);
    }
    page.headings.dedup();
    // The row of an empty heading may have been that of a bullet that is gone now.
    let lines = &page.lines;
    page.headings
        .retain(|&row| lines.get(row).is_some_and(|line| !line.trim().is_empty()));
    page.main = page.main.map(at).filter(|&row| row < total);
    for link in &mut page.links {
        link.line = at(link.line);
    }
    for image in &mut page.images {
        image.line = at(image.line);
    }
    for video in &mut page.videos {
        video.line = at(video.line);
    }
    for run in &mut page.runs {
        run.line = at(run.line);
    }
    for paint in &mut page.backgrounds {
        let end = at(paint.line + paint.height);
        paint.line = at(paint.line);
        paint.height = end - paint.line;
    }
    for place in &mut page.places {
        let end = at((place.y + place.height) as usize) as u32;
        place.y = at(place.y as usize) as u32;
        place.height = end - place.y;
    }
    for border in &mut page.borders {
        let end = at(border.line + border.height);
        border.line = at(border.line);
        border.height = end - border.line;
    }
    for layer in &mut page.layers {
        let end = at(layer.line + layer.height);
        layer.line = at(layer.line);
        layer.height = end - layer.line;
        let count = |heights: &mut dyn Iterator<Item = usize>| heights.filter(|h| *h > 0).count();
        layer.backgrounds = count(
            &mut page.backgrounds[..layer.backgrounds]
                .iter()
                .map(|b| b.height),
        );
        layer.borders = count(&mut page.borders[..layer.borders].iter().map(|b| b.height));
    }
    if let Some(popup) = &mut page.popup {
        let end = at(popup.line + popup.height);
        popup.line = at(popup.line);
        popup.height = end - popup.line;
    }
    page.layers.retain(|layer| layer.height > 0);
    page.backgrounds.retain(|paint| paint.height > 0);
    page.borders.retain(|border| border.height > 0);
    page.dock = page.dock.map(at).filter(|start| *start < page.lines.len());
}
