//! Marks that a page does not have as text: list numbers, `::before` and `::after`, exponents
//! and bars.
use super::*;

/// Longest text one pseudo-element adds.
const MAX_GENERATED: usize = 200;

/// The number of a list item; `last` remembers the one numbered before.
pub(super) fn item_number(item: ElementRef<'_>, last: &mut Option<(ego_tree::NodeId, i32)>) -> i32 {
    let value = |el: ElementRef<'_>, name: &str| {
        el.value()
            .attr(name)
            .and_then(|text| text.trim().parse::<i32>().ok())
    };
    let list = item.parent().and_then(ElementRef::wrap);
    let reversed = list.is_some_and(|list| list.value().attr("reversed").is_some());
    let step = if reversed { -1 } else { 1 };
    let items = |list: ElementRef<'_>| {
        list.children()
            .filter_map(ElementRef::wrap)
            .filter(|el| el.value().name() == "li")
            .count() as i32
    };
    let mut steps = 0i32;
    let mut current = item;
    let number = loop {
        if let Some(number) = value(current, "value") {
            break number;
        }
        // Items are mostly laid out in order, so the one before is known.
        if let Some((_, number)) = last.filter(|(id, _)| *id == current.id()) {
            break number;
        }
        let Some(previous) = current
            .prev_siblings()
            .filter_map(ElementRef::wrap)
            .find(|el| el.value().name() == "li")
        else {
            break list.map_or(1, |list| {
                value(list, "start").unwrap_or(if reversed { items(list) } else { 1 })
            });
        };
        current = previous;
        steps += 1;
    };
    let number = number.saturating_add(steps.saturating_mul(step));
    *last = Some((item.id(), number));
    number
}

/// What `::before` or `::after` adds to an element, with its style.
pub(super) fn generated_content(
    sheet: &scopes::Sheets,
    element: ElementRef<'_>,
    style: &crate::css::Style,
    after: bool,
) -> Option<(String, crate::css::Style)> {
    if style.hidden
        || style.flex
        || style.grid
        || matches!(
            element.value().name(),
            "html" | "body" | "img" | "video" | "input" | "select" | "textarea" | "br" | "hr"
        )
    {
        return None;
    }
    let style = sheet.generated(element, style, after)?;
    // Out of the flow these are badges, tooltips and overlays placed by the pixel.
    if style.hidden || style.invisible || style.positioned_outside_flow || style.height == Some(0) {
        return None;
    }
    let text = crate::css::content_text(style.content.as_deref()?, element)?;
    // Icon fonts keep their pictures in the private use areas.
    let private = |c: char| matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{10ffff}');
    if text.contains(private) {
        return None;
    }
    let text: String = safe_text(&text).chars().take(MAX_GENERATED).collect();
    // A mark alone in an empty element is a drawing: a caret, a close button, a star.
    if !text.contains(char::is_alphanumeric) && crate::html_tree::text(element).trim().is_empty() {
        return None;
    }
    (!text.is_empty()).then_some((text, style))
}

impl Layout {
    #[inline(never)]
    pub(super) fn paint_text(
        &mut self,
        id: ego_tree::NodeId,
        text: &str,
        style: &crate::css::Style,
    ) -> Result<()> {
        self.set_paint(style);
        let text = &*style.transform.apply(text);
        match style.white_space {
            crate::css::WhiteSpace::Normal => self.normal_node(id, text),
            crate::css::WhiteSpace::Preserve => self.pre(text),
            crate::css::WhiteSpace::PreserveWrap => self.pre_wrap(text),
            crate::css::WhiteSpace::PreserveLines => self.flow(text, true),
        }
    }
    /// `<hr>` is a line even where a page draws it with a background or a picture.
    #[inline(never)]
    pub(super) fn rule(style: &mut crate::css::Style) {
        if style.borders.iter().all(|side| side.cells() == 0) {
            style.borders[0] = crate::css::BorderSide {
                style: crate::css::BorderStyle::Solid,
                color: Some("#808080".into()),
                ..Default::default()
            };
        }
    }
    /// Elements drawn as one mark instead of from their children.
    pub(super) fn paint_whole(
        &mut self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
    ) -> Result<bool> {
        match element.value().name() {
            "sup" => self.exponent(element),
            "progress" | "meter" => self.bar(element, style),
            _ => Ok(false),
        }
    }
    /// The bullet or the number of a list item. What follows stays clear of it.
    #[inline(never)]
    pub(super) fn item_marker(
        &mut self,
        item: ElementRef<'_>,
        style: &crate::css::Style,
    ) -> Result<()> {
        let number = match style.list_style {
            crate::css::ListStyle::Bullet => 0,
            _ => item_number(item, &mut self.last_item),
        };
        let marker = style.list_style.marker(number);
        self.normal(&marker)?;
        self.item_row = Some((self.page.lines.len(), marker));
        self.space = true;
        let hangs = style.block != Some(false)
            && self.align == 0
            && self.floats.is_empty()
            && self.cells < self.left + 8
            && self.width > self.cells + 12
            && !self.line.trim().contains(' ');
        if hangs {
            self.push(' ')?;
            self.cells += 1;
            self.space = false;
            self.left = self.cells;
        }
        Ok(())
    }
    /// The text of `::before` or `::after` with its style, if it says something here.
    pub(super) fn generated(
        &self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
        after: bool,
    ) -> Option<(String, crate::css::Style)> {
        if self.page.reader {
            return None;
        }
        generated_content(&self.sheet, element, style, after)
    }
    #[inline(never)]
    pub(super) fn paint_generated(
        &mut self,
        element: ElementRef<'_>,
        style: &crate::css::Style,
        after: bool,
    ) -> Result<()> {
        let Some((text, own)) = self.generated(element, style, after) else {
            return Ok(());
        };
        let block = own.block == Some(true);
        if block && !self.marker_only_line() {
            self.boundary()?;
        }
        self.space |= own.margin[3] + own.padding[3] > 0;
        self.set_paint(&own);
        self.normal(&own.transform.apply(&text))?;
        self.space |= own.margin[1] + own.padding[1] > 0;
        if block {
            self.boundary()?;
        }
        self.set_paint(style);
        Ok(())
    }
    /// `10<sup>5</sup>` must not read as 105. Notes and ordinals stay as they are.
    #[inline(never)]
    fn exponent(&mut self, element: ElementRef<'_>) -> Result<bool> {
        let text = crate::html_tree::text(element);
        let text = text.trim();
        let follows = !self.space
            && self
                .line
                .ends_with(|c: char| c.is_alphanumeric() || matches!(c, ')' | ']'));
        if !follows
            || text.is_empty()
            || text.chars().count() > 4
            || !text.contains(|c: char| c.is_ascii_digit())
            || !text
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '−'))
            || element.descendants().any(|node| {
                node.value()
                    .as_element()
                    .is_some_and(|el| matches!(el.name(), "a" | "button"))
            })
        {
            return Ok(false);
        }
        // These three are in every console font.
        let small: Option<String> = text
            .chars()
            .map(|c| match c {
                '1' => Some('¹'),
                '2' => Some('²'),
                '3' => Some('³'),
                _ => None,
            })
            .collect();
        self.word(&small.unwrap_or_else(|| format!("^{text}")))?;
        Ok(true)
    }
    /// `<progress>` and `<meter>`; their own text is for browsers without them.
    #[inline(never)]
    fn bar(&mut self, element: ElementRef<'_>, style: &crate::css::Style) -> Result<bool> {
        let number = |name: &str| {
            let value = element.value().attr(name)?.trim().parse::<f64>().ok()?;
            value.is_finite().then_some(value)
        };
        let Some(value) = number("value") else {
            return Ok(false);
        };
        let low = if element.value().name() == "meter" {
            number("min").unwrap_or(0.0)
        } else {
            0.0
        };
        let high = number("max").unwrap_or(1.0);
        if style.invisible || high <= low {
            return Ok(false);
        }
        let share = ((value - low) / (high - low)).clamp(0.0, 1.0);
        let full = (share * 10.0).round() as usize;
        self.word(&format!("[{}{}]", "#".repeat(full), "-".repeat(10 - full)))?;
        self.space = true;
        self.word(&format!("{:.0}%", share * 100.0))?;
        Ok(true)
    }
}
