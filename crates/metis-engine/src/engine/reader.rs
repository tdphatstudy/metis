//! Build a reading view from the same admitted tree and cascade. Only explicit
//! article and main landmarks qualify. Scripts keep their original DOM.
use super::*;
use crate::css::Style;

fn role(element: ElementRef<'_>) -> &str {
    element.value().attr("role").unwrap_or("").trim()
}

pub(super) fn secondary(element: ElementRef<'_>) -> bool {
    let el = element.value();
    matches!(el.name(), "nav" | "aside")
        || el.attr("aria-hidden") == Some("true")
        || ["navigation", "complementary", "banner", "contentinfo"]
            .iter()
            .any(|name| role(element).eq_ignore_ascii_case(name))
}

impl Layout {
    pub(super) fn reading_root<'a>(
        &self,
        document: &'a Html,
    ) -> Option<(ElementRef<'a>, Style, usize)> {
        let selector = Selector::parse("main,article,[role=main i],[role=article i]")
            .expect("static selector");
        let mut article: Option<(ElementRef<'a>, Style, usize)> = None;
        let mut multiple = false;
        for candidate in document.select(&selector).take(32) {
            if !crate::html_tree::active(candidate) || secondary(candidate) {
                continue;
            }
            let Some((inherited, depth)) = self.reading_parent(candidate) else {
                continue;
            };
            let style = self.element_style(candidate, &inherited);
            if style.hidden || style.invisible || style.fixed {
                continue;
            }
            let entry = (candidate, inherited, depth);
            if candidate.value().name() == "main" || role(candidate).eq_ignore_ascii_case("main") {
                return Some(entry);
            }
            // A list of sibling articles without a main landmark is ambiguous.
            // Keep the entire page instead of dropping all but the first post.
            if let Some((previous, _, _)) = &article {
                if !candidate.ancestors().any(|node| node.id() == previous.id()) {
                    multiple = true;
                }
            } else {
                article = Some(entry);
            }
        }
        if multiple {
            None
        } else {
            article
        }
    }

    fn reading_parent(&self, target: ElementRef<'_>) -> Option<(Style, usize)> {
        let parents: Vec<_> = target
            .ancestors()
            .filter_map(ElementRef::wrap)
            .take(257)
            .collect();
        if parents.len() > 255 {
            return None;
        }
        let mut style = Style::default();
        for &ancestor in parents.iter().rev() {
            if skips_layout(ancestor)
                || secondary(ancestor)
                || self.closed_summary(*ancestor).is_some()
            {
                return None;
            }
            style = self.element_style(ancestor, &style);
            if style.hidden || style.fixed {
                return None;
            }
        }
        Some((style, parents.len() + 1))
    }
}

/// Keep visibility, text flow, preformatted code and semantic emphasis. Drop
/// page chrome, positioning and fixed box constraints that narrow an article.
pub(super) fn style(style: &mut Style, tag: &str) {
    if style.flex || style.grid || is_block_tag(tag) {
        style.block = Some(true);
    }
    style.margin = [0; 4];
    if matches!(
        tag,
        "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre" | "blockquote"
    ) {
        style.margin[0] = 1;
    }
    style.padding = [0; 4];
    style.borders = Default::default();
    style.background = None;
    style.color = None;
    style.width = None;
    style.min_width = None;
    style.max_width = None;
    style.height = None;
    style.auto_margin_left = false;
    style.auto_margin_right = false;
    style.no_marker = false;
}
