//! Fixed bars: top ones are laid out first, bottom ones after the content.
use super::*;

impl Layout {
    /// Lays out top-fixed elements ahead of the document and records them so
    /// the main walk skips them.
    pub(super) fn hoist_top_fixed(&mut self, document: &Html) -> Result<()> {
        let mut found: Vec<(ego_tree::NodeId, crate::css::Style, usize)> = Vec::new();
        let mut sunk: Vec<(ego_tree::NodeId, crate::css::Style, usize, bool)> = Vec::new();
        let mut stack = vec![(document.tree.root(), crate::css::Style::default(), 0usize)];
        while let Some((node, parent, depth)) = stack.pop() {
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
                if crate::css::Sheet::pins_to_top(&style) {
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
                    next.push((child, style, depth + 1));
                }
            }
            // Pop siblings in document order so hoisted bars keep it too.
            stack.extend(next.into_iter().rev());
        }
        self.hoisted = found
            .iter()
            .map(|(id, _, _)| *id)
            .chain(sunk.iter().map(|(id, _, _, _)| *id))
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
}
