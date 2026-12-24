//! Fixed bars: top ones are laid out first, bottom ones after the content.
use super::*;

impl Layout {
    /// Lays out top-fixed elements ahead of the document and records them so
    /// the main walk skips them.
    pub(super) fn hoist_top_fixed(&mut self, document: &Html) -> Result<()> {
        let mut found: Vec<(ego_tree::NodeId, crate::css::Style, usize)> = Vec::new();
        let mut sunk: Vec<(ego_tree::NodeId, crate::css::Style, usize, bool)> = Vec::new();
        let mut stack = vec![(
            document.tree.root(),
            crate::css::Style::default(),
            0usize,
            false,
        )];
        // An empty sheet over the whole page belongs to the dialog after it.
        let mut backdrop = false;
        while let Some((node, parent, depth, outside)) = stack.pop() {
            let mut next = Vec::new();
            let summary = self.closed_summary(node);
            for child in node.children() {
                // Fixed descendants must not escape a closed disclosure during the prepass.
                if summary.is_some_and(|shown| shown.id() != child.id()) {
                    continue;
                }
                let Some(element) = ElementRef::wrap(child) else {
                    continue;
                };
                if skips_layout(element) || depth > 64 {
                    continue;
                }
                let style = self.sheet.style_allowed(
                    element,
                    &parent,
                    self.policy.inline(
                        element.value().attr("style").unwrap_or(""),
                        false,
                        true,
                        None,
                    ),
                );
                if style.hidden {
                    continue;
                }
                let covers = style.fixed
                    && style.has_top
                    && style.has_bottom
                    && style.has_left
                    && style.has_right
                    && !style.invisible;
                // A chat box in a corner leaves the page usable; only what blocks it is a window.
                let modal = outside
                    || covers
                    || element.value().name() == "dialog"
                    || element.value().attr("aria-modal") == Some("true")
                    || backdrop && style.fixed && !(style.has_bottom && !style.has_top);
                backdrop |= covers && crate::html_tree::text(element).trim().is_empty();
                let outside = outside || covers;
                if modal && !style.invisible && self.opens_dialog(element) {
                    // The last one lies on top; the others stay where the page has them.
                    self.dialog = Some((child.id(), parent.clone(), depth));
                    continue;
                }
                if crate::css::Sheet::pins_to_top(&style) && !holds_dialog(element) {
                    if found.len() < 4 {
                        found.push((child.id(), parent.clone(), depth));
                    }
                } else if style.fixed && style.has_bottom && !style.has_top {
                    // Pinned to the bottom of the viewport: it belongs after the content, wherever
                    // the page's markup puts it (a cookie banner is often the first child of body).
                    if sunk.len() < 4 {
                        // A short control at the right edge stays pinned (the dock); the rest
                        // (cookie banners) is simply the end of the page.
                        let pinned =
                            style.has_right && !style.has_left && crate::css::is_launcher(element);
                        sunk.push((child.id(), parent.clone(), depth, pinned));
                    }
                } else {
                    next.push((child, style, depth + 1, outside));
                }
            }
            // Pop siblings in document order so hoisted bars keep it too.
            stack.extend(next.into_iter().rev());
        }
        self.hoisted = found
            .iter()
            .map(|(id, _, _)| *id)
            .chain(sunk.iter().map(|(id, _, _, _)| *id))
            .chain(self.dialog.iter().map(|(id, _, _)| *id))
            .collect();
        self.sunk = sunk;
        for (id, parent, depth) in found {
            if let Some(node) = document.tree.get(id) {
                self.hoisting = Some(id);
                self.walk(node, depth, &parent)?;
                self.hoisting = None;
            }
        }
        Ok(())
    }
    /// Whether a positioned element is a dialog that is open in front of the page.
    fn opens_dialog(&self, element: ElementRef<'_>) -> bool {
        self.live
            && !self.page.reader
            && dialog(element)
            && element.value().attr("aria-hidden") != Some("true")
            && !crate::html_tree::text(element).trim().is_empty()
    }
    /// Lay out the open dialog as rows of their own after the page's.
    pub(super) fn finish_dialog(&mut self, document: &Html) -> Result<()> {
        let Some((id, parent, depth)) = self.dialog.take() else {
            return Ok(());
        };
        let Some(element) = document.tree.get(id).and_then(ElementRef::wrap) else {
            return Ok(());
        };
        let room = self.page_width.saturating_sub(4).max(1);
        let style = self.element_style(element, &parent);
        let mut budget = 2000;
        let (_, natural, _) = self.intrinsic(element, &parent, depth, &mut budget);
        let mut width = match (style.width, style.max_width) {
            (Some(length), _) => length.resolve(self.page_width),
            (None, Some(length)) => natural.min(length.resolve(self.page_width)),
            _ => natural.min(72),
        };
        // A full-screen wrapper says nothing about the box inside it.
        if width >= self.page_width {
            width = natural.min(72);
        }
        self.hoisting = Some(id);
        let fragment = self.panel(element, &parent, depth, width.clamp(room.min(24), room))?;
        self.hoisting = None;
        self.boundary()?;
        let line = self.page.lines.len();
        let (width, height) = (fragment.width, fragment.lines.len());
        let spare = self.page_width.saturating_sub(width);
        let column = match (style.has_left, style.has_right) {
            (false, true) => spare,
            (true, false) if !style.auto_margin_left => 0,
            _ => spare / 2,
        };
        self.stamp(fragment, line, column)?;
        self.page.popup = Some(Popup {
            line,
            height,
            column,
            width,
        });
        Ok(())
    }
}
pub(super) fn dialog(element: ElementRef<'_>) -> bool {
    let el = element.value();
    el.name() == "dialog"
        || el.attr("aria-modal") == Some("true")
        || matches!(el.attr("role"), Some("dialog" | "alertdialog"))
}
pub(super) fn holds_dialog(element: ElementRef<'_>) -> bool {
    element
        .descendants()
        .take(400)
        .filter_map(ElementRef::wrap)
        .any(dialog)
}
