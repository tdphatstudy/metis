use super::*;

impl Layout {
    /// Intrinsic (min-content, max-content, is-block) outer widths in cells.
    pub(super) fn intrinsic(
        &self,
        element: ElementRef<'_>,
        parent: &crate::css::Style,
        depth: usize,
        budget: &mut usize,
    ) -> (usize, usize, bool) {
        use crate::css::Length;
        if skips_layout(element) {
            return (0, 0, false);
        }
        if *budget == 0 || depth > 64 {
            return (1, 16, false);
        }
        *budget -= 1;
        let style = self.element_style(element, parent);
        if style.hidden {
            return (0, 0, false);
        }
        let tag = element.value().name();
        let block = style.block.unwrap_or_else(|| is_block_tag(tag));
        let summary = self.closed_summary(*element);
        let children = || {
            element
                .children()
                .filter(|child| summary.is_none_or(|shown| shown.id() == child.id()))
        };
        let borders = style.borders[1].cells() + style.borders[3].cells();
        let inner_edges = style.padding[1] + style.padding[3] + borders;
        let outer_edges = inner_edges + style.margin[1] + style.margin[3];
        let word_width = |text: &str| UnicodeWidthStr::width(text);
        let (mut min, mut max) = match tag {
            "br" | "hr" => (0, 0),
            "img" | "video" if self.measured_picture(element, &style).is_some() => {
                // It shrinks with its box, down to something that still shows what it is.
                let columns = self.measured_picture(element, &style).unwrap_or(0);
                return (
                    columns.min(12) + outer_edges,
                    columns + outer_edges,
                    block && !style.inline_box,
                );
            }
            "img" | "video" | "canvas" => {
                let alt = element.value().attr("alt").unwrap_or("").trim();
                let longest = alt.split_whitespace().map(word_width).max().unwrap_or(0);
                (longest.min(12), word_width(alt).min(48))
            }
            "input" if element.value().attr("type") == Some("hidden") => (0, 0),
            "select" => {
                let width = word_width(&select_text(element)) + 4;
                (width.min(12), width)
            }
            "input" | "textarea" => (8, 24),
            "progress" | "meter" if element.value().attr("value").is_some() => (12, 17),
            _ if style.flex || style.grid => {
                let mut min = 0;
                let mut max = 0;
                let mut count = 0usize;
                for child in children() {
                    let (cmin, cmax) = match child.value() {
                        Node::Text(text) => {
                            let words = text.split_whitespace().collect::<Vec<_>>();
                            (
                                words.iter().map(|w| word_width(w)).max().unwrap_or(0),
                                if words.is_empty() {
                                    0
                                } else {
                                    word_width(&words.join(" "))
                                },
                            )
                        }
                        Node::Element(_) => {
                            let child = ElementRef::wrap(child).expect("element");
                            let (cmin, cmax, _) = self.intrinsic(child, &style, depth + 1, budget);
                            (cmin, cmax)
                        }
                        _ => (0, 0),
                    };
                    if cmax == 0 {
                        continue;
                    }
                    min = min.max(cmin);
                    max += cmax;
                    count += 1;
                }
                (min, max + style.column_gap * count.saturating_sub(1))
            }
            _ => {
                let mut min = 0;
                let mut max = 0;
                let mut line = 0;
                let mut space = false;
                for child in children() {
                    match child.value() {
                        Node::Text(text) => {
                            let words = text.split_whitespace().collect::<Vec<_>>();
                            if words.is_empty() {
                                continue;
                            }
                            min = min.max(words.iter().map(|w| word_width(w)).max().unwrap_or(0));
                            if line > 0 && !space && text.starts_with(char::is_whitespace) {
                                line += 1;
                            }
                            line += word_width(&words.join(" "));
                            space = text.ends_with(char::is_whitespace);
                            line += usize::from(space);
                        }
                        Node::Element(_) => {
                            let child = ElementRef::wrap(child).expect("element");
                            if child.value().name() == "br" {
                                max = max.max(line);
                                line = 0;
                                space = false;
                                continue;
                            }
                            let (cmin, cmax, cblock) =
                                self.intrinsic(child, &style, depth + 1, budget);
                            min = min.max(cmin);
                            if cblock {
                                max = max.max(line).max(cmax);
                                line = 0;
                                space = false;
                            } else if cmax > 0 {
                                line += cmax;
                                space = false;
                            }
                        }
                        _ => {}
                    }
                }
                (min, max.max(line))
            }
        };
        for after in [false, true] {
            if let Some((text, own)) = self.generated(element, &style, after) {
                let width = word_width(&text);
                min = min.max(text.split_whitespace().map(word_width).max().unwrap_or(0));
                max = if own.block == Some(true) {
                    max.max(width)
                } else {
                    max + width
                };
            }
        }
        if matches!(tag, "a" | "button") || self.summary_open(element).is_some() {
            // Numbered terminal actions add a `[n] ` marker.
            // The marker is glued to the first word: "[16]41" cannot be split.
            let marker = (self.page.links.len() + 1).ilog10() as usize + 3;
            max += marker;
            min = (min + marker).max(5);
        }
        let box_adjust = |n: usize| {
            if style.border_box {
                n.saturating_sub(inner_edges)
            } else {
                n
            }
        };
        if let Some(Length::Cells(n)) = style.width {
            // The CSS width wins, except that it never chops a word shorter than
            // WORD_FLOOR: the content's own minimum keeps it whole.
            min = box_adjust(n).max(min.min(WORD_FLOOR));
            max = min;
        }
        if let Some(Length::Cells(n)) = style.max_width {
            max = max.min(box_adjust(n));
            min = min.min(max);
        }
        if let Some(Length::Cells(n)) = style.min_width {
            min = min.max(box_adjust(n));
            max = max.max(min);
        }
        if matches!(tag, "img" | "video") {
            // The alt text is painted in cells whatever the CSS pixel size says.
            let longest = image_label(element.value(), &style)
                .split_whitespace()
                .map(word_width)
                .max()
                .unwrap_or(0)
                .min(12);
            min = min.max(longest);
            max = max.max(min);
        }
        if matches!(tag, "a" | "button") && crate::html_tree::text(element).trim().is_empty() {
            // Icon-only actions paint their aria-label or title after a marker.
            if let Some(label) = action_label_for(element) {
                let label = label.trim();
                let longest = label.split_whitespace().map(word_width).max().unwrap_or(0);
                max = max.max(word_width(label) + 5);
                min = min.max(longest + 5);
            }
        }
        (
            min + outer_edges,
            max + outer_edges,
            block && !style.inline_box,
        )
    }
    /// The columns a picture wants by itself; without a source there is none to draw.
    #[inline(never)]
    fn measured_picture(
        &self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
    ) -> Option<usize> {
        let el = element.value();
        if el.name() != "img" {
            return None;
        }
        self.picture_box(&super::fragment::picture_source(element)?, style, None)
            .map(|(columns, _)| columns)
    }
    /// Widens a narrow explicit block width so no word (or image alt text) is chopped.
    /// An icon's column is too narrow for its description, which would run down the screen a
    /// few letters at a time. A browser shows the icon there, not the text.
    pub(super) fn squeezed(&self, label: &str) -> bool {
        let room = self.width.saturating_sub(self.left);
        room <= 8
            && label.chars().count() > room * 2
            && label
                .split_whitespace()
                .any(|word| UnicodeWidthStr::width(word) > room)
    }
    /// The name of an action that painted no text, after its number.
    #[inline(never)]
    pub(super) fn action_text(&mut self, label: &str) -> Result<()> {
        self.normal(" ")?;
        self.normal(if self.squeezed(label) { "▪" } else { label })
    }
    /// The row a first `main` landmark may start at, when this element is one.
    #[inline(never)]
    pub(super) fn main_start(&self, element: &scraper::node::Element) -> Option<usize> {
        let main = element.name() == "main"
            || element
                .attr("role")
                .is_some_and(|role| role.trim().eq_ignore_ascii_case("main"));
        (main && self.page.main.is_none()).then_some(self.page.lines.len())
    }
    /// Record the first row with text the landmark painted, once its subtree is laid out.
    #[inline(never)]
    pub(super) fn close_main(&mut self, start: usize) {
        let text = (start..self.page.lines.len()).find(|&i| !self.page.lines[i].trim().is_empty());
        let pending = (!self.line.trim().is_empty()).then_some(self.page.lines.len());
        self.page.main = text.or(pending);
    }
    /// The text an image paints. Kept out of `walk` so deep documents do not pay for it in stack
    /// per level.
    #[inline(never)]
    pub(super) fn image_text<'a>(
        &self,
        el: &'a scraper::node::Element,
        style: &crate::css::Style,
    ) -> std::borrow::Cow<'a, str> {
        let label = picture_text(el, style, &self.link_index);
        if self.squeezed(&label) {
            return "▪".into();
        }
        label
    }
    /// Kept out of `walk` so deep documents do not pay for it in stack per level.
    #[inline(never)]
    pub(super) fn word_floor(
        &self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
        depth: usize,
        width: usize,
    ) -> usize {
        let mut width = width;
        if style.width.is_some()
            && style.max_width.is_none()
            && style.min_width.is_none()
            && width < WORD_FLOOR
        {
            width = width.max(self.longest_word(element, style, depth).min(WORD_FLOOR));
        }
        // An image paints its alt text, so a 24px avatar still needs the longest alt
        // word (up to twelve cells) to avoid one letter per line.
        if matches!(element.value().name(), "img" | "video") {
            let longest = image_label(element.value(), style)
                .split_whitespace()
                .map(UnicodeWidthStr::width)
                .max()
                .unwrap_or(0);
            width = width.max(longest.min(WORD_FLOOR));
        }
        width
    }
    /// The longest unbreakable word under `element`, ignoring the element's own CSS
    /// width (which is what a narrow explicit width would otherwise cut it down to).
    pub(super) fn longest_word(
        &self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
        depth: usize,
    ) -> usize {
        let mut longest = 0;
        let mut budget = 400;
        for child in element.children() {
            match child.value() {
                Node::Text(text) => {
                    longest = longest.max(
                        text.split_whitespace()
                            .map(UnicodeWidthStr::width)
                            .max()
                            .unwrap_or(0),
                    );
                }
                Node::Element(_) => {
                    if let Some(child) = ElementRef::wrap(child) {
                        longest =
                            longest.max(self.intrinsic(child, style, depth + 1, &mut budget).0);
                    }
                }
                _ => {}
            }
        }
        longest
    }
}

/// The text that stands for a picture: nothing new when a link beside it says the same, and
/// only the start of a description long enough to fill the screen.
pub(super) fn picture_text<'a>(
    el: &'a scraper::node::Element,
    style: &crate::css::Style,
    links: &super::links::Index,
) -> std::borrow::Cow<'a, str> {
    let label = image_label(el, style);
    let repeats_link = el.attr("alt").is_some()
        && links
            .texts
            .contains(&label.split_whitespace().collect::<Vec<_>>().join(" "));
    if repeats_link {
        return "▪".into();
    }
    // A long description (photo captions, accessibility prose) would fill the screen; the
    // image preview shows it whole.
    const LABEL_LIMIT: usize = 80;
    if label.chars().count() > LABEL_LIMIT {
        let end = label
            .char_indices()
            .nth(LABEL_LIMIT - 1)
            .map_or(label.len(), |(i, _)| i);
        return format!("{}…", label[..end].trim_end()).into();
    }
    label.into()
}
