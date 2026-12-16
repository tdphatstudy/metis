//! CSS matches the owning tree. Layout and inheritance follow the projected
//! tree, where a slot may contain a child from a different scope.
use crate::css::{Sheet, Style, MAX_RULES};
use scraper::{ElementRef, Html, Node};
use std::collections::HashMap;

fn scope(element: ElementRef<'_>) -> Option<usize> {
    element.value().attr("data-metis-scope")?.parse().ok()
}

pub(super) struct Sheets {
    pub(super) document: Sheet,
    components: HashMap<usize, Sheet>,
    empty: Sheet,
    selectors: Option<Html>,
    width: usize,
    remaining: usize,
}

impl Sheets {
    pub(super) fn new(width: usize, document: &Html, scoped: bool) -> Self {
        Self {
            document: Sheet::new(width),
            components: HashMap::new(),
            empty: Sheet::new(width),
            selectors: scoped.then(|| selector_tree(document)),
            width,
            remaining: MAX_RULES,
        }
    }

    pub(super) fn matches_media(&self, media: Option<&str>) -> bool {
        self.document.matches_media(media)
    }

    pub(super) fn add_inline(&mut self, style: ElementRef<'_>, text: &str) {
        if let Some(id) = self.selectors.as_ref().and_then(|_| scope(style)) {
            if self.remaining > 0 {
                self.components
                    .entry(id)
                    .or_insert_with(|| Sheet::new(self.width))
                    .add_bounded(text, &mut self.remaining);
            }
        } else {
            self.document.add(text);
        }
    }

    pub(super) fn style_allowed(
        &self,
        element: ElementRef<'_>,
        parent: &Style,
        inline: bool,
    ) -> Style {
        let Some(tree) = &self.selectors else {
            return self.document.style_allowed(element, parent, inline);
        };
        let sheet = match scope(element) {
            Some(id) => self.components.get(&id).unwrap_or(&self.empty),
            None => &self.document,
        };
        let original = tree
            .tree
            .get(element.id())
            .and_then(ElementRef::wrap)
            .expect("selector tree preserves node ids");
        sheet.style_allowed(original, parent, inline)
    }
}

/// Reparent only in a copy. A projected light child belongs back under the
/// host. Each shadow tree has its own fragment, so ancestor and sibling
/// combinators cannot cross a root. Read all edges from the immutable tree.
fn selector_tree(document: &Html) -> Html {
    let mut result = document.clone();
    let mut fragments = HashMap::new();
    for element in document
        .tree
        .root()
        .descendants()
        .filter_map(ElementRef::wrap)
    {
        let Some(parent) = element.parent().and_then(ElementRef::wrap) else {
            continue;
        };
        let owner = scope(element);
        if owner == scope(parent) {
            continue;
        }
        let destination = parent
            .ancestors()
            .take(256)
            .filter_map(ElementRef::wrap)
            .find(|ancestor| scope(*ancestor) == owner)
            .map(|ancestor| ancestor.id())
            .unwrap_or_else(|| {
                *fragments
                    .entry(owner)
                    .or_insert_with(|| result.tree.orphan(Node::Fragment).id())
            });
        result
            .tree
            .get_mut(destination)
            .expect("selector parent")
            .append_id(element.id());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_and_grouped_rules_share_a_budget_between_shadow_roots() {
        let document = Html::parse_document(
            r#"<style data-metis-scope="1">@media (min-width:1px){p,b{display:none}}</style>
            <style data-metis-scope="2">p{display:none}</style>
            <p data-metis-scope="1">Hidden</p><p data-metis-scope="2">Visible</p>"#,
        );
        let mut sheets = Sheets::new(80, &document, true);
        sheets.remaining = 2;
        for el in document.tree.nodes().filter_map(ElementRef::wrap) {
            match el.value().name() {
                "style" => sheets.add_inline(el, &el.text().collect::<String>()),
                "p" => assert_eq!(
                    sheets.style_allowed(el, &Style::default(), true).hidden,
                    scope(el) == Some(1)
                ),
                _ => {}
            }
        }
        assert_eq!(sheets.remaining, 0);
    }
}
