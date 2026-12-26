//! CSS matches the owning tree. Layout and inheritance follow the projected
//! tree, where a slot may contain a child from a different scope.
use crate::css::{ShadowContext, Sheet, Style, MAX_RULES};
use ego_tree::NodeId;
use scraper::{ElementRef, Html, Node};
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{Hash as _, Hasher as _},
    rc::Rc,
    sync::Arc,
};

// Fixed positioning, track measurement and painting can visit a node many
// times. This cache lives for one render only. Check all inherited state,
// including custom properties, before reusing a result.
#[derive(Default)]
struct StyleCache {
    entries: HashMap<NodeId, (Style, Style, bool)>,
    maps: std::collections::HashSet<*const crate::css_variables::Computed>,
    bytes: usize,
}
impl StyleCache {
    fn get(&self, id: NodeId, parent: &Style, inline: bool) -> Option<Style> {
        let (key, result, allowed) = self.entries.get(&id)?;
        (*allowed == inline && key == parent).then(|| result.clone())
    }
    fn insert(&mut self, id: NodeId, parent: &Style, result: &Style, inline: bool) {
        const MAX_BYTES: usize = 3 * 1024 * 1024;
        if self.bytes >= MAX_BYTES || self.entries.len() >= 2048 || self.entries.contains_key(&id) {
            return;
        }
        let mut cost = 2 * std::mem::size_of::<Style>();
        for (index, style) in [parent, result].into_iter().enumerate() {
            if !style.grid_areas.is_empty() || style.columns.is_some() {
                return;
            }
            cost += [&style.grid_area, &style.color, &style.background]
                .into_iter()
                .flatten()
                .map(String::len)
                .sum::<usize>();
            cost += style
                .borders
                .iter()
                .filter_map(|s| s.color.as_ref())
                .map(String::len)
                .sum::<usize>();
            if !self.maps.contains(&Arc::as_ptr(&style.variables))
                && (index == 0 || !Arc::ptr_eq(&parent.variables, &result.variables))
            {
                cost += style.variables.cost();
            }
        }
        if self.bytes + cost <= MAX_BYTES {
            self.maps.extend([
                Arc::as_ptr(&parent.variables),
                Arc::as_ptr(&result.variables),
            ]);
            self.entries
                .insert(id, (parent.clone(), result.clone(), inline));
            self.bytes += cost;
        }
    }
}

fn scope(element: ElementRef<'_>) -> Option<usize> {
    element.value().attr("data-metis-scope")?.parse().ok()
}

pub(super) struct Sheets {
    pub(super) document: Sheet,
    components: HashMap<usize, Rc<Sheet>>,
    /// The texts a component's sheet was made of, and the sheet of every such list.
    pieces: HashMap<usize, Vec<u64>>,
    built: HashMap<Vec<u64>, Rc<Sheet>>,
    empty: Sheet,
    selectors: Option<Html>,
    hosts: HashMap<usize, NodeId>,
    roots: HashMap<NodeId, usize>,
    viewport: crate::Viewport,
    remaining: usize,
    cache: RefCell<StyleCache>,
    /// Show what `visibility` hides; see `render_parsed_view`.
    pub(super) reveal: bool,
    /// `visibility` hid something.
    pub(super) veiled: std::cell::Cell<bool>,
}

impl Sheets {
    pub(super) fn may_have_fixed(&self) -> bool {
        self.document.may_have_fixed() || self.built.values().any(|sheet| sheet.may_have_fixed())
    }

    pub(super) fn new(viewport: impl Into<crate::Viewport>, document: &Html, scoped: bool) -> Self {
        let viewport = viewport.into();
        let mut hosts = HashMap::new();
        let selectors = scoped.then(|| selector_tree(document, &mut hosts));
        let roots = hosts.iter().map(|(&id, &node)| (node, id)).collect();
        Self {
            document: Sheet::new(viewport),
            components: HashMap::new(),
            pieces: HashMap::new(),
            built: HashMap::new(),
            empty: Sheet::new(viewport),
            selectors,
            hosts,
            roots,
            viewport,
            remaining: MAX_RULES,
            cache: Default::default(),
            reveal: false,
            veiled: Default::default(),
        }
    }

    pub(super) fn plain(&self) -> bool {
        self.selectors.is_none() && self.document.is_empty()
    }
    pub(super) fn matches_media(&self, media: Option<&str>) -> bool {
        self.document.matches_media(media)
    }

    pub(super) fn add_inline(&mut self, style: ElementRef<'_>, text: &str) {
        if let Some(id) = self.selectors.as_ref().and_then(|_| scope(style)) {
            let pieces = self.pieces.entry(id).or_default();
            let mut hasher = std::hash::DefaultHasher::new();
            text.hash(&mut hasher);
            pieces.push(hasher.finish());
            if let Some(sheet) = self.built.get(pieces) {
                self.components.insert(id, sheet.clone());
            } else if self.remaining > 0 {
                // Instances of a component have the same styles, so few lists are ever built.
                let mut sheet = self
                    .components
                    .get(&id)
                    .map_or_else(|| Sheet::new(self.viewport), |sheet| (**sheet).clone());
                // A copy of the styles before this one takes room as they did.
                self.remaining = self.remaining.saturating_sub(sheet.size());
                sheet.add_bounded(text, &mut self.remaining);
                let sheet = Rc::new(sheet);
                self.built.insert(pieces.clone(), sheet.clone());
                self.components.insert(id, sheet);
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
        if self.document.large() || self.selectors.is_some() {
            if let Some(style) = self.cache.borrow().get(element.id(), parent, inline) {
                return style;
            }
            let style = self.compute(element, parent, inline);
            self.cache
                .borrow_mut()
                .insert(element.id(), parent, &style, inline);
            return style;
        }
        self.unveiled(self.document.style_allowed(element, parent, inline))
    }

    fn unveiled(&self, mut style: Style) -> Style {
        if style.invisible {
            self.veiled.set(true);
            style.invisible = !self.reveal;
        }
        style
    }

    /// Text that style sheets put before or after the content of an element.
    pub(super) fn generated(
        &self,
        element: ElementRef<'_>,
        style: &Style,
        after: bool,
    ) -> Option<Style> {
        let Some(tree) = &self.selectors else {
            return self.document.generated(element, style, after);
        };
        let sheet = match scope(element) {
            Some(id) => self.components.get(&id)?,
            None => &self.document,
        };
        let original = tree.tree.get(element.id()).and_then(ElementRef::wrap)?;
        sheet.generated(original, style, after)
    }

    fn compute(&self, element: ElementRef<'_>, parent: &Style, inline: bool) -> Style {
        let Some(tree) = &self.selectors else {
            return self.unveiled(self.document.style_allowed(element, parent, inline));
        };
        let lookup = |id| tree.tree.get(id).and_then(ElementRef::wrap);
        let sheet_for = |el| match scope(el) {
            Some(id) => self
                .components
                .get(&id)
                .map_or(&self.empty, |sheet| &**sheet),
            None => &self.document,
        };
        let sheet = sheet_for(element);
        let original = lookup(element.id()).expect("selector tree preserves node ids");
        let mut contexts = Vec::new();
        if let Some(inner) = self
            .roots
            .get(&element.id())
            .and_then(|id| self.components.get(id))
        {
            contexts.push((&**inner, ShadowContext::Host));
        }
        let projected_parent = element.parent().and_then(ElementRef::wrap);
        if let Some(host) = scope(element)
            .and_then(|id| self.hosts.get(&id))
            .and_then(|id| lookup(*id))
        {
            let direct = projected_parent.is_some_and(|el| el.id() == host.id());
            contexts.push((sheet, ShadowContext::Inside(host, direct)));
            if element.value().attr("part").is_some() {
                contexts.push((sheet_for(host), ShadowContext::Part(host)));
            }
        }
        if let Some(slot) = projected_parent.filter(|el| {
            el.value().name() == "slot" && scope(*el).is_some() && scope(*el) != scope(element)
        }) {
            if let Some(original_slot) = lookup(slot.id()) {
                contexts.push((sheet_for(slot), ShadowContext::Slotted(original_slot)));
            }
        }
        self.unveiled(sheet.scoped_style(original, parent, inline, &contexts))
    }
}

/// Reparent only in a copy. A projected light child belongs back under the
/// host. Each shadow tree has its own fragment, so ancestor and sibling
/// combinators cannot cross a root. Read all edges from the immutable tree.
fn selector_tree(document: &Html, hosts: &mut HashMap<usize, NodeId>) -> Html {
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
                if let Some(id) = owner {
                    hosts.entry(id).or_insert(parent.id());
                }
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

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn cached_style_respects_inline_policy_and_inherited_variables() {
        let document = Html::parse_document("<p style='color:red'>target</p>");
        let mut sheets = Sheets::new(80, &document, false);
        sheets.document.add(&"p{color:var(--ink)}".repeat(65));
        let p = document
            .select(&scraper::Selector::parse("p").unwrap())
            .next()
            .unwrap();
        let mut parent = Style::default();
        Arc::make_mut(&mut parent.variables).insert("--ink".into(), Some("green".into()));
        let get = |parent: &Style, allow| sheets.style_allowed(p, parent, allow).color;
        assert_eq!(get(&parent, true).as_deref(), Some("red"));
        assert_eq!(sheets.cache.borrow().entries.len(), 1);
        assert_eq!(get(&parent, false).as_deref(), Some("green"));
        Arc::make_mut(&mut parent.variables).insert("--ink".into(), Some("blue".into()));
        assert_eq!(get(&parent, false).as_deref(), Some("blue"));
        assert_eq!(get(&parent, true).as_deref(), Some("red"));
    }
}
