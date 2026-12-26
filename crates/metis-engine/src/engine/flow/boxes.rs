//! The DOM and its styles turned into boxes. Numbered actions, forms, pictures and players are
//! listed here in document order; where they stand is filled in when the boxes are painted.
use super::super::fixed::{dialog, holds_dialog};
use super::super::fragment::{picture_cells, picture_source, unmeasured};
use super::super::generated::{generated_content, item_number};
use super::super::links::{self, is_icon_twin, repeats_link};
use super::super::sizing::picture_text;
use super::super::{
    action_label_for, drawn_name, drawn_state, is_block_tag, menu_toggle_name, painted_label,
    safe_text, scopes, scripted_control, select_text, skips_layout, toggle_named_by, Image, Link,
    Page, Pictures, TextStyle, Video, INSIDE_FRAME, MAX_NODES, WORD_FLOOR,
};
use super::drawing;
use super::inline::{Anchor, Inline, Item, Picture};
use super::style;
use super::tree::{Kind, Node as Box_, Tree};
use crate::css::{Align, Length, Style, WhiteSpace};
use anyhow::{bail, Result};
use ego_tree::NodeRef;
use scraper::{node::Node, ElementRef};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use unicode_width::UnicodeWidthStr;

/// Paint style of text that keeps its cells and shows nothing (`visibility: hidden`).
pub(super) const UNSEEN: u16 = u16::MAX;
/// Boxes after which a repeated link no longer counts as the one just before.
const NEAR: usize = 6;
const MAX_COLUMNS: usize = 64;
/// Boxes inside boxes. Placing them recurses, so deeper ones only break the line.
const MAX_NESTING: usize = 48;
/// Menus and tooltips that may lie over a page at once, and how tall one may be before it is
/// simply a part of the page.
const MAX_OVERLAYS: usize = 8;
const MAX_OVERLAY_ROWS: f32 = 40.0;
const MAX_ROWS: usize = 4096;

pub(super) struct Source<'a> {
    pub(super) sheet: &'a scopes::Sheets,
    pub(super) policy: &'a crate::csp::Policy,
    pub(super) links: &'a links::Index,
    pub(super) pictures: Option<Rc<Pictures>>,
    /// Scripts run on the page: its buttons and disclosures can be used.
    pub(super) live: bool,
    pub(super) row: usize,
}

/// The content of one box while its children are walked.
#[derive(Default)]
struct Flow {
    children: Vec<usize>,
    /// Inline content not yet closed into a box.
    run: Vec<Item>,
    align: u8,
    longest: usize,
    chars: usize,
    /// How much of it was there before the waiting text.
    earlier: usize,
    /// How many of the words so far have a letter in them.
    spoken: usize,
    action: bool,
    /// A video stands somewhere in it.
    player: bool,
    /// A flex or grid container: every element child is a box of its own.
    items: bool,
    areas: Vec<Vec<String>>,
    /// The named lines between its columns.
    lines: Vec<(String, i32)>,
    /// Whether the waiting text has words that stay on their line, and words that may wrap.
    held: bool,
    free: bool,
    /// Elements inside the waiting text and the items they hold.
    marks: Vec<(u32, std::ops::Range<usize>)>,
    /// The number of the table cell it is the content of.
    owner: Option<u32>,
}

impl Flow {
    /// Notes whether words waiting to be set may be broken onto a second line.
    fn wraps_as(&mut self, text: &str, css: &Style) {
        if !text.trim().is_empty() {
            self.held |= css.nowrap;
            self.free |= !css.nowrap;
        }
    }

    fn new(css: &Style) -> Self {
        Self {
            align: css.text_align,
            items: css.flex || css.flex_column || css.grid,
            areas: css.grid_areas.clone(),
            lines: css
                .named_columns
                .as_ref()
                .map_or_else(Vec::new, |named| named.lines.clone()),
            ..Self::default()
        }
    }
}

/// The longest name, with its number and a space after each word, that stays on one line in a
/// control made for an icon.
const ICON_NAME: usize = 25;

pub(super) struct Builder<'a> {
    pub(super) page: Page,
    pub(super) tree: Tree,
    pub(super) styles: Vec<TextStyle>,
    source: Source<'a>,
    visited: usize,
    nesting: usize,
    width: usize,
    written_frames: usize,
    /// Elements around the current one that are too narrow for a name.
    narrow: usize,
    /// Text and pictures emitted so far.
    seen: usize,
    /// Bytes of the drawings listed so far, and the parts they may refer to.
    drawn: usize,
    parts: Option<Rc<drawing::Parts>>,
    labels: Option<crate::forms::Labels>,
    /// Markers waiting for the content they belong to.
    pending: Vec<Item>,
    /// The number of a form that waits for the form's only field: the form and its link.
    form_mark: Option<(ego_tree::NodeId, usize)>,
    /// The checkboxes and radio buttons that a label names, by their id.
    choices: Option<HashMap<String, ego_tree::NodeId>>,
    /// The words that links and buttons are named by, under the id of what holds them.
    names: Option<HashMap<String, String>>,
    /// Those that are drawn at their label, being out of sight themselves.
    labelled: HashSet<ego_tree::NodeId>,
    /// A box whose words the waiting number of the link laid over it goes to.
    card: Option<ego_tree::NodeId>,
    /// How many boxes there were when each link was listed.
    linked_at: Vec<usize>,
    last_item: Option<(ego_tree::NodeId, i32)>,
    /// Boxes a browser pins to the viewport, and the window in front of the page.
    top: Vec<usize>,
    banners: Vec<usize>,
    /// Bars pinned to the bottom, waiting for the rest of the page; `late` while reading them.
    later: Vec<(ego_tree::NodeId, std::boxed::Box<Style>, usize)>,
    late: bool,
    pub(super) pinned: Vec<usize>,
    window: Option<usize>,
    /// Columns pinned beside the page, each in the holder that takes no rows from it.
    pub(super) asides: Vec<usize>,
    /// Inside of one.
    aside: bool,
    has_main: bool,
    /// Inside a fixed layer that covers the page, or after an empty one (its backdrop).
    covering: bool,
    /// Boxes around this place that others are positioned in.
    holders: usize,
    backdrop: bool,
    pub(super) overlays: Vec<Overlay>,
}

/// A menu opened over the page: where its place in the page is, and what to draw there.
pub(super) struct Overlay {
    pub(super) anchor: usize,
    pub(super) root: usize,
    pub(super) right: bool,
    /// The column and row that a script worked out for it.
    pub(super) spot: Option<(usize, usize)>,
}

/// Whether anything of this run would be seen or can be acted on.
fn shows(run: &[Item]) -> bool {
    run.iter().any(|item| match item {
        Item::Text { text, space, .. } => match space {
            WhiteSpace::Normal | WhiteSpace::PreserveLines => !text.trim().is_empty(),
            _ => !text.is_empty(),
        },
        Item::Space => false,
        _ => true,
    })
}

/// Cells of text waiting in a run since its last forced break.
fn run_cells(run: &[Item]) -> usize {
    run.iter()
        .rev()
        .take_while(|item| !matches!(item, Item::Break))
        .map(|item| match item {
            Item::Text { text, .. } | Item::Marker { text, .. } => {
                UnicodeWidthStr::width(text.trim())
            }
            Item::Space => 1,
            Item::Picture(_) => 8,
            _ => 0,
        })
        .sum()
}

/// Padding keeps two buttons apart on a screen. In running text it does not separate words.
/// A second showing of a neighbour, hidden from readers: what a looping carousel or a
/// scrolling strip of notices adds so that it never runs out.
fn copies_a_sibling(element: ElementRef<'_>) -> bool {
    let words = |element: ElementRef<'_>| {
        let mut words = String::new();
        for part in element.text().flat_map(str::split_whitespace) {
            words.push_str(part);
            if words.len() > 512 {
                break;
            }
        }
        words
    };
    let hidden = |element: ElementRef<'_>| element.value().attr("aria-hidden") == Some("true");
    if !hidden(element) {
        return false;
    }
    let text = words(element);
    !text.is_empty()
        && element
            .parent()
            .into_iter()
            .flat_map(|parent| parent.children())
            .filter_map(ElementRef::wrap)
            .take(64)
            .any(|other| other.id() != element.id() && !hidden(other) && words(other) == text)
}

fn action_padding(element: ElementRef<'_>, css: &Style, side: usize) -> bool {
    match element.value().name() {
        "button" => true,
        "a" => css.padding[side] > 0,
        _ => false,
    }
}

/// The sides of a box that has any, with colours the page can carry: the border's own, or the
/// text's. One that cannot be read is left to the terminal.
fn frame(
    mut sides: [crate::css::BorderSide; 4],
    css: &Style,
) -> Option<std::boxed::Box<[crate::css::BorderSide; 4]>> {
    let usable = |color: &String| {
        color.len() <= 64 && (color == "transparent" || crate::colors::rgb(color).is_some())
    };
    sides.iter().any(|side| side.cells() > 0).then(|| {
        for side in &mut sides {
            side.color = side
                .color
                .take()
                .or_else(|| css.color.clone())
                .filter(usable);
        }
        std::boxed::Box::new(sides)
    })
}

/// The link, button or menu title a picture is part of.
fn control_of(element: ElementRef<'_>) -> Option<ElementRef<'_>> {
    element
        .ancestors()
        .filter_map(ElementRef::wrap)
        .take(4)
        .find(|parent| matches!(parent.value().name(), "a" | "button" | "summary"))
}

/// A picture described by the very words written beside it in the same control.
fn repeats_words(element: ElementRef<'_>, label: &str) -> bool {
    let words = |text: &str| {
        let mut words = text.split_whitespace().map(str::to_lowercase);
        words.by_ref().take(40).collect::<Vec<_>>()
    };
    let said = words(label);
    !said.is_empty()
        && control_of(element)
            .is_some_and(|control| words(&crate::html_tree::text(control)) == said)
}

/// Many pictures, in a box that shows no words: a layer that moves behind the page, not a bar above it.
fn is_wall(element: ElementRef<'_>) -> bool {
    let pictures = element
        .descendants()
        .filter_map(ElementRef::wrap)
        .filter(|child| matches!(child.value().name(), "img" | "svg" | "video"));
    pictures.take(4).count() == 4
}

/// A picture without a name that is at most 20px on one side and outside of any control: old pages
/// push things apart with them, and a mark in its place would only look like a list.
fn is_spacer(element: ElementRef<'_>, css: &Style, known: Option<&(u32, u32)>) -> bool {
    let small = |side: Option<Option<Length>>| matches!(side.flatten(), Some(Length::Cells(cells)) if cells <= 2);
    let unnamed = ["alt", "title", "aria-label"].iter().all(|name| {
        let name = element.value().attr(name);
        name.is_none_or(|name| name.trim().is_empty())
    });
    let tiny = known.is_some_and(|&(w, h)| {
        (1..=20).contains(&w.min(h)) && css.picture.width.flatten().is_none()
    });
    unnamed
        && (small(css.picture.width) || small(css.picture.height) || tiny)
        && control_of(element).is_none()
}

/// A picture at most 32px or three cells wide inside a link or button that also has words.
fn icon_beside_words(element: ElementRef<'_>, css: &Style) -> bool {
    let small = match css.picture.width.flatten() {
        Some(Length::Cells(cells)) => cells <= 3,
        _ => element
            .value()
            .attr("width")
            .and_then(|width| width.trim().parse::<u32>().ok())
            .is_some_and(|width| width <= 32),
    };
    small
        && control_of(element)
            .is_some_and(|control| !crate::html_tree::text(control).trim().is_empty())
}

fn clean(text: &str, limit: usize) -> String {
    safe_text(text)
        .replace(['\n', '\t'], " ")
        .chars()
        .take(limit)
        .collect()
}

impl<'a> Builder<'a> {
    pub(super) fn new(page: Page, source: Source<'a>) -> Self {
        Self {
            page,
            tree: Tree::default(),
            styles: vec![TextStyle::default()],
            source,
            visited: 0,
            nesting: 0,
            width: 0,
            written_frames: 0,
            narrow: 0,
            seen: 0,
            drawn: 0,
            parts: None,
            labels: None,
            pending: Vec::new(),
            form_mark: None,
            card: None,
            choices: None,
            names: None,
            labelled: HashSet::new(),
            linked_at: Vec::new(),
            last_item: None,
            top: Vec::new(),
            banners: Vec::new(),
            later: Vec::new(),
            late: false,
            pinned: Vec::new(),
            window: None,
            asides: Vec::new(),
            aside: false,
            has_main: false,
            covering: false,
            holders: 0,
            backdrop: false,
            overlays: Vec::new(),
        }
    }

    /// Builds every box and returns the root, `width` cells wide.
    pub(super) fn build(&mut self, root: NodeRef<'_, Node>, width: usize) -> Result<usize> {
        self.width = width;
        let mut flow = Flow::default();
        let style = Style::default();
        for child in root.children() {
            self.walk(child, &style, &mut flow, 1)?;
        }
        flow.run.append(&mut self.pending);
        self.close_run(&mut flow)?;
        self.late = true;
        let tree = root.tree();
        for (id, parent, depth) in std::mem::take(&mut self.later) {
            if let Some(node) = tree.get(id) {
                let mut after = Flow::default();
                self.walk(node, &parent, &mut after, depth)?;
                after.run.append(&mut self.pending);
                self.close_run(&mut after)?;
                flow.children.append(&mut after.children);
            }
        }
        let mut children = std::mem::take(&mut self.top);
        children.append(&mut flow.children);
        children.append(&mut self.banners);
        children.extend(self.window);
        children.extend_from_slice(&self.pinned);
        let mut root = Box_::new(
            taffy::Style {
                display: taffy::Display::Block,
                size: taffy::Size {
                    width: taffy::Dimension::length(width as f32),
                    height: taffy::Dimension::auto(),
                },
                ..Default::default()
            },
            Kind::Block,
        );
        root.children = children;
        self.add(root)
    }

    fn add(&mut self, node: Box_) -> Result<usize> {
        if self.tree.nodes.len() >= MAX_NODES {
            bail!("Page layout is too complex");
        }
        self.tree.nodes.push(node);
        Ok(self.tree.nodes.len() - 1)
    }

    /// Puts the open inline content into a box of its own.
    fn close_run(&mut self, flow: &mut Flow) -> Result<()> {
        if !shows(&flow.run) {
            flow.run.clear();
            flow.marks.clear();
            return Ok(());
        }
        let inline = Inline {
            fold: false,
            solid: 0,
            items: std::mem::take(&mut flow.run),
            align: flow.align,
            nowrap: flow.held && !flow.free,
            lines: Vec::new(),
            pictures: self.source.pictures.clone(),
            marks: std::mem::take(&mut flow.marks),
        };
        let style = taffy::Style {
            display: taffy::Display::Block,
            ..Default::default()
        };
        let mut node = Box_::new(style, Kind::Inline(Box::new(inline)));
        node.decor.longest = flow.longest;
        node.decor.chars = flow.chars - std::mem::replace(&mut flow.earlier, flow.chars);
        node.decor.action = flow.action;
        (flow.held, flow.free) = (false, false);
        let node = self.add(node)?;
        flow.children.push(node);
        Ok(())
    }

    /// The number scripts know an element by, on a page that runs them.
    fn number(&self, element: ElementRef<'_>) -> Option<u32> {
        let number = element.value().attr("data-metis-node-id")?;
        number.parse().ok().filter(|_| self.source.live)
    }

    fn paint(&mut self, css: &Style) -> u16 {
        if css.invisible {
            return UNSEEN;
        }
        let style = TextStyle {
            color: css.color.clone(),
            background: css.background.clone(),
            bold: css.bold,
            italic: css.italic,
            underline: css.underline,
            strike: css.strike,
        };
        match self.styles.iter().position(|known| *known == style) {
            Some(index) => index as u16,
            None if self.styles.len() < 4096 => {
                self.styles.push(style);
                (self.styles.len() - 1) as u16
            }
            None => 0,
        }
    }

    fn emit(&mut self, flow: &mut Flow, item: Item) {
        // The numbers waiting in front take the first word with them.
        let lead: usize = self
            .pending
            .iter()
            .map(|marker| match marker {
                Item::Marker {
                    text, space_after, ..
                } => UnicodeWidthStr::width(text.as_str()) + usize::from(*space_after),
                _ => 0,
            })
            .sum();
        let content = match &item {
            Item::Text { text, space, .. } => {
                let words = !text.trim().is_empty();
                if words {
                    for (index, word) in text.split_whitespace().enumerate() {
                        let width = UnicodeWidthStr::width(word);
                        let unit = width + if index == 0 { lead } else { 0 };
                        flow.longest = flow.longest.max(unit.min(WORD_FLOOR));
                        flow.chars += unit + 1;
                        flow.spoken += usize::from(word.contains(char::is_alphabetic));
                    }
                }
                words || !matches!(space, WhiteSpace::Normal | WhiteSpace::PreserveLines)
            }
            Item::Picture(picture)
                if self.source.pictures.is_some() || !picture.label.trim().is_empty() =>
            {
                if self.source.pictures.is_none() {
                    for (index, word) in picture.label.split_whitespace().enumerate() {
                        let width = UnicodeWidthStr::width(word);
                        let unit = width + if index == 0 { lead } else { 0 };
                        flow.longest = flow.longest.max(unit.min(WORD_FLOOR.max(12)));
                        flow.chars += width + 1;
                    }
                }
                // A link's number and at least a little of its picture share a row.
                if lead > 0 {
                    flow.longest = flow.longest.max((lead + 2).min(WORD_FLOOR));
                }
                true
            }
            _ => false,
        };
        if content {
            self.seen += 1;
            flow.run.append(&mut self.pending);
        }
        flow.run.push(item);
    }

    fn say(&mut self, flow: &mut Flow, text: &str, css: &Style) {
        let style = self.paint(css);
        flow.wraps_as(text, css);
        self.emit(
            flow,
            Item::Text {
                text: text.to_owned(),
                style,
                space: WhiteSpace::Normal,
            },
        );
    }

    /// Lists a link and returns its number.
    fn link(&mut self, mut link: Link) -> usize {
        link.line = 0;
        self.page.links.push(link);
        self.linked_at.push(self.tree.nodes.len());
        self.page.links.len()
    }

    /// Lists a link whose number stands before what follows.
    fn numbered(&mut self, link: Link, css: &Style, mark: &str) {
        let number = self.link(link);
        let style = self.paint(css);
        self.pending.push(Item::Marker {
            text: format!("[{number}]{mark}"),
            style,
            link: Some(number - 1),
            space_after: false,
        });
    }

    fn walk(
        &mut self,
        node: NodeRef<'_, Node>,
        parent: &Style,
        flow: &mut Flow,
        depth: usize,
    ) -> Result<()> {
        self.visited += 1;
        if depth > 256 || self.visited > MAX_NODES {
            bail!("DOM complexity limit exceeded");
        }
        match node.value() {
            Node::Text(text) => {
                let text = parent.transform.apply(text);
                if flow.items && text.trim().is_empty() {
                    return Ok(());
                }
                let style = self.paint(parent);
                flow.wraps_as(&text, parent);
                self.emit(
                    flow,
                    Item::Text {
                        text: text.into_owned(),
                        style,
                        space: parent.white_space,
                    },
                );
                Ok(())
            }
            Node::Element(_) => {
                let element = ElementRef::wrap(node).expect("element node");
                self.element(element, parent, flow, depth)
            }
            _ => Ok(()),
        }
    }

    fn own_style(&self, element: ElementRef<'_>, parent: &Style) -> std::boxed::Box<Style> {
        let mut style = std::boxed::Box::new(self.source.sheet.style_allowed(
            element,
            parent,
            self.source.policy.inline(
                element.value().attr("style").unwrap_or(""),
                false,
                true,
                None,
            ),
        ));
        // A page cannot be scrolled sideways: space at one side never takes most of it.
        let most = (self.width / 3).max(1);
        for side in [1, 3] {
            style.margin[side] = style.margin[side].min(most);
            style.padding[side] = style.padding[side].min(most);
        }
        style
    }

    /// Whether an inline box has boxes of its own inside, and so cannot be part of a line.
    /// Lists are not counted deeper down: a row of tags is one built of items made inline.
    fn holds_blocks(&self, element: ElementRef<'_>, css: &Style) -> bool {
        let structure = element
            .descendants()
            .skip(1)
            .take(64)
            .filter_map(ElementRef::wrap)
            .any(|inner| {
                matches!(
                    inner.value().name(),
                    "div"
                        | "p"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "table"
                        | "section"
                        | "article"
                        | "figure"
                        | "blockquote"
                )
            });
        // A menu item whose link fills it is such a box too.
        structure
            || element
                .children()
                .filter_map(ElementRef::wrap)
                .take(8)
                .any(|child| {
                    let style = self.own_style(child, css);
                    style.block == Some(true)
                        && !style.inline_box
                        && !style.hidden
                        && !style.positioned_outside_flow
                })
    }

    /// The checkboxes and radio buttons that some label names by their id.
    fn choices(&mut self, element: ElementRef<'_>) -> &HashMap<String, ego_tree::NodeId> {
        self.choices.get_or_insert_with(|| {
            let root = element.ancestors().last().unwrap_or(*element);
            let all = || root.descendants().filter_map(ElementRef::wrap);
            let named: HashSet<&str> = all()
                .filter(|label| label.value().name() == "label")
                .filter_map(|label| label.value().attr("for"))
                .take(1_024)
                .collect();
            let mut found = HashMap::new();
            for input in all().filter(|input| is_choice(*input)) {
                if let Some(id) = input.value().attr("id").filter(|id| named.contains(id)) {
                    found.entry(id.to_owned()).or_insert(input.id());
                }
            }
            found
        })
    }

    /// A small mark laid over a picture: the camera or the arrow in the corner of a photo. There
    /// is no room for it on the picture here, and beside or below it says nothing.
    fn is_badge(&self, element: ElementRef<'_>, css: &Style, flow: &Flow) -> bool {
        let pictured = |items: &[Item]| items.iter().any(|i| matches!(i, Item::Picture(_)));
        css.positioned_outside_flow
            && matches!(css.width, Some(Length::Cells(1..=4)))
            && !matches!(element.value().name(), "a" | "button" | "input" | "summary")
            && element.value().attr("role").is_none()
            && element.value().attr("data-metis-click").is_none()
            && crate::html_tree::text(element).trim().is_empty()
            && (pictured(&flow.run)
                || flow.children.last().is_some_and(|&last| {
                    matches!(&self.tree.nodes[last].kind,
                        Kind::Inline(inline) if pictured(&inline.items))
                }))
            && !element
                .descendants()
                .filter_map(ElementRef::wrap)
                .take(16)
                .any(|e| matches!(e.value().name(), "a" | "button" | "input" | "video"))
    }

    fn is_labelled(&mut self, input: ElementRef<'_>) -> bool {
        is_choice(input)
            && input
                .value()
                .attr("id")
                .is_some_and(|id| self.choices(input).get(id) == Some(&input.id()))
    }

    /// The checkbox or radio button of a label that the page keeps out of sight: it paints
    /// the label as a switch, a tab or a menu button, and pressing that is the only way.
    fn unseen_choice<'n>(&mut self, label: ElementRef<'n>, css: &Style) -> Option<ElementRef<'n>> {
        let choice = match label.value().attr("for") {
            Some(id) => {
                let node = *self.choices(label).get(id)?;
                ElementRef::wrap(label.tree().get(node)?)?
            }
            None => label
                .descendants()
                .take(64)
                .filter_map(ElementRef::wrap)
                .find(|input| is_choice(*input))?,
        };
        if menu_toggle_name(choice).is_some()
            || choice.value().attr("disabled").is_some()
            || self.labelled.contains(&choice.id())
        {
            return None;
        }
        // The dots of a slide show are labels too, and their empty boxes would tell nothing.
        if crate::html_tree::text(label).trim().is_empty() {
            return None;
        }
        let style = self.own_style(choice, css);
        (style.hidden || style.invisible || style.tucked).then_some(choice)
    }

    /// The summary that stands for a closed disclosure of a page that runs scripts.
    fn closed_summary<'n>(&self, element: ElementRef<'n>) -> Option<ElementRef<'n>> {
        let el = element.value();
        if !self.source.live || el.name() != "details" || el.attr("open").is_some() {
            return None;
        }
        element
            .children()
            .filter_map(ElementRef::wrap)
            .find(|child| child.value().name() == "summary")
            .filter(|summary| summary.value().attr("data-metis-node-id").is_some())
    }

    /// Whether this summary opens (`false`) or closes (`true`) its disclosure.
    fn summary_open(&self, element: ElementRef<'_>) -> Option<bool> {
        if !self.source.live || element.value().name() != "summary" {
            return None;
        }
        let parent = ElementRef::wrap(element.parent()?)?;
        let first = parent.value().name() == "details"
            && !element
                .prev_siblings()
                .filter_map(ElementRef::wrap)
                .any(|s| s.value().name() == "summary");
        first.then(|| parent.value().attr("open").is_some())
    }

    fn element(
        &mut self,
        element: ElementRef<'_>,
        parent: &Style,
        flow: &mut Flow,
        depth: usize,
    ) -> Result<()> {
        let el = element.value();
        let tag = el.name();
        if tag == "iframe" {
            return self.frame(element, parent, flow);
        }
        if skips_layout(element) || copies_a_sibling(element) {
            return Ok(());
        }
        // A label that only repeats the name its menu toggle already shows.
        if let Some(toggle) = toggle_named_by(element) {
            let style = self.own_style(toggle, parent);
            if !style.hidden && !style.invisible {
                return Ok(());
            }
        }
        flow.action |= matches!(tag, "a" | "button");
        let mut css = self.own_style(element, parent);
        // A box to tick is three cells wide, however few pixels the page gives it.
        if is_choice(element) {
            let tight = |width: Option<Length>| matches!(width, Some(Length::Cells(0..=2)));
            css.width = css.width.filter(|_| !tight(css.width));
            css.max_width = css.max_width.filter(|_| !tight(css.max_width));
        }
        if tag == "html" {
            self.page.canvas = self.canvas(&css);
        } else if tag == "body" {
            // The root's background paints the canvas; the body only supplies one when the
            // root has none (CSS 2.1 §14.2).
            let root = self.page.canvas.background.clone();
            self.page.canvas = self.canvas(&css);
            if root.is_some() {
                self.page.canvas.background = root;
            }
        }
        if css.hidden && !(css.preview && self.source.pictures.is_some()) {
            return Ok(());
        }
        let closed = element
            .parent()
            .and_then(ElementRef::wrap)
            .is_some_and(|p| p.value().name() == "details" && p.value().attr("open").is_none());
        if css.positioned_outside_flow && tag != "summary" && closed {
            return Ok(());
        }
        // A "skip to content" link waits outside the page until the keyboard reaches it.
        if css.positioned_outside_flow
            && tag == "a"
            && el
                .attr("href")
                .is_some_and(|href| href.len() > 1 && href.starts_with('#'))
            && crate::html_tree::text(element)
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("skip")
        {
            return Ok(());
        }
        if tag == "br" {
            flow.run.push(Item::Break);
            return Ok(());
        }
        if css.contents {
            return self.children(element, &css, flow, depth);
        }
        if self.labelled.contains(&element.id())
            || (css.tucked || css.invisible) && self.is_labelled(element)
        {
            return Ok(());
        }
        // What is pinned to the bottom of the screen is read after the page, wherever the
        // markup has it (a cookie banner is often the first child of the body).
        let aside = self.is_aside(&css);
        if css.fixed
            && css.has_bottom
            && !css.has_top
            && !aside
            && !self.late
            && self.later.len() < 4
        {
            self.later
                .push((element.id(), Box::new(parent.clone()), depth));
            return Ok(());
        }
        let covers = css.fixed
            && css.has_top
            && css.has_bottom
            && css.has_left
            && css.has_right
            && !css.invisible;
        // A chat box in a corner leaves the page usable; only what blocks it is a window.
        let corner = css.has_bottom && !css.has_top;
        let modal = self.covering
            || covers
            || tag == "dialog"
            || el.attr("aria-modal") == Some("true")
            || self.backdrop && css.fixed && !corner;
        self.backdrop |= covers && crate::html_tree::text(element).trim().is_empty();
        let floated = css.float_side != 0 && !css.positioned_outside_flow;
        // A card or chip that holds blocks cannot be part of a line of text.
        // A closed disclosure in a line shows its summary there, which is a box by itself only
        // in a disclosure that is one.
        let inline = |style: &Style| style.inline_box || style.inline_block;
        let closed_in_line = |box_: &Self, summary: ElementRef<'_>, style: &Style| {
            inline(style) && !box_.holds_blocks(summary, style)
        };
        let folded = match tag {
            "details" => self
                .closed_summary(element)
                .is_some_and(|summary| closed_in_line(self, summary, &css)),
            "summary" => {
                element
                    .parent()
                    .and_then(ElementRef::wrap)
                    .and_then(|details| self.closed_summary(details))
                    == Some(element)
                    && closed_in_line(self, element, parent)
            }
            _ => false,
        };
        if self.is_badge(element, &css, flow) {
            return Ok(());
        }
        let atomic = !folded && inline(&css) && self.holds_blocks(element, &css);
        let block = atomic
            || flow.items
            || floated
            || css.fixed
            || tag == "table"
            || matches!(tag, "td" | "th") && css.borders.iter().any(|side| side.cells() > 0)
            || css.block.unwrap_or_else(|| is_block_tag(tag)) && !css.inline_box && !folded;
        if !block {
            if css.margin[3] > 0 || action_padding(element, &css, 3) {
                flow.run.push(Item::Space);
            }
            if el
                .attr("role")
                .is_some_and(|role| role.eq_ignore_ascii_case("heading"))
                && el.attr("aria-hidden") != Some("true")
                && !css.invisible
            {
                flow.run.push(Item::Anchor(Anchor::Heading));
            }
            let (start, boxes) = (flow.run.len(), flow.children.len());
            self.content(element, &css, flow, depth)?;
            // One that blocks tore apart has no single place.
            if flow.children.len() == boxes && flow.run.len() > start {
                if let Some(number) = self.number(element) {
                    flow.marks.push((number, start..flow.run.len()));
                }
            }
            if css.margin[1] > 0 || action_padding(element, &css, 1) {
                flow.run.push(Item::Space);
            }
            return Ok(());
        }
        // A float met after a few words starts on their row, so its box goes in front of them.
        let beside = floated && run_cells(&flow.run) + 20 < self.width;
        if !beside {
            self.close_run(flow)?;
        }
        if self.nesting >= MAX_NESTING {
            self.content(element, &css, flow, depth)?;
            return self.close_run(flow);
        }
        let mut inner = Flow::new(&css);
        let covering = self.covering;
        self.covering |= covers;
        self.nesting += 1;
        self.aside |= aside;
        self.holders += usize::from(css.holds_positioned);
        self.content(element, &css, &mut inner, depth)?;
        self.holders -= usize::from(css.holds_positioned);
        self.aside &= !aside;
        self.nesting -= 1;
        self.covering = covering;
        self.close_run(&mut inner)?;
        let before = flow.children.len();
        self.finish_box(element, &css, modal, inner, flow)?;
        if atomic && flow.children.len() > before {
            if let Some(&node) = flow.children.last() {
                self.tree.nodes[node].decor.atomic = true;
            }
        }
        Ok(())
    }

    fn canvas(&self, css: &Style) -> TextStyle {
        if css.invisible {
            return TextStyle::default();
        }
        TextStyle {
            color: css.color.clone(),
            background: css.background.clone(),
            bold: css.bold,
            italic: css.italic,
            underline: css.underline,
            strike: css.strike,
        }
    }

    /// What an element shows: its own marks, generated text and children.
    fn content(
        &mut self,
        element: ElementRef<'_>,
        css: &Style,
        flow: &mut Flow,
        depth: usize,
    ) -> Result<()> {
        if element.value().name() == "label" && !css.invisible {
            if let Some(choice) = self.unseen_choice(element, css) {
                self.labelled.insert(choice.id());
                let start = flow.run.len();
                self.marks(choice, css, flow)?;
                // In a label that is a row, the box goes with the first words, not in a column.
                if flow.items && start <= flow.run.len() {
                    self.pending.extend(flow.run.drain(start..));
                }
            }
        }
        let label = self.marks(element, css, flow)?;
        let seen = self.seen;
        let icon_column = matches!(css.width, Some(Length::Cells(1..=8)));
        self.narrow += usize::from(icon_column);
        self.generated(element, css, flow, false)?;
        match element.value().name() {
            "sup" if self.exponent(element, css, flow) => {}
            "progress" | "meter" if self.bar(element, css, flow) => {}
            "table" => self.table(element, css, flow, depth)?,
            "select" => {}
            "svg" if self.drawing(element, css, flow) => {}
            _ if css.backdrop.is_some() && self.backdrop(element, css, flow) => {}
            _ => self.children(element, css, flow, depth)?,
        }
        if let Some((_, number)) = self.form_mark.take_if(|(form, _)| *form == element.id()) {
            // Its field was out of sight.
            self.open_form(number, css, flow);
        }
        if self.card == Some(element.id()) {
            // The words the number waited for were out of sight.
            self.card = None;
            flow.run.append(&mut self.pending);
        }
        self.generated(element, css, flow, true)?;
        let in_icon_column = self.narrow > 0;
        self.narrow -= usize::from(icon_column);
        if let Some(label) = label {
            if seen == self.seen && css.positioned_outside_flow {
                if let Some((card, ahead)) = covered_card(element, &label) {
                    if ahead {
                        self.card = Some(card);
                    } else {
                        flow.run.append(&mut self.pending);
                    }
                    return Ok(());
                }
            }
            if seen == self.seen {
                let invented = label.is_empty();
                let mut label = safe_text(&painted_label(&label, *element));
                // A name read off an address would run down an icon's column.
                if invented && in_icon_column && !label.is_empty() {
                    label = "\u{25aa}".into();
                }
                if !label.trim().is_empty() {
                    if let Some(Item::Marker { space_after, .. }) = self.pending.last_mut() {
                        *space_after = true;
                    }
                    self.say(flow, &label, css);
                }
                // A number with nothing to name it must not move on to unrelated text.
                flow.run.append(&mut self.pending);
            }
        }
        Ok(())
    }

    fn children(
        &mut self,
        element: ElementRef<'_>,
        css: &Style,
        flow: &mut Flow,
        depth: usize,
    ) -> Result<()> {
        if let Some(summary) = self.closed_summary(element) {
            return self.walk(*summary, css, flow, depth + 1);
        }
        if flow.items && css.order == 0 {
            let mut ordered: Vec<_> = element.children().collect();
            let order = |node: &NodeRef<'_, Node>| {
                ElementRef::wrap(*node).map_or(0, |child| self.own_style(child, css).order)
            };
            if ordered.iter().any(|child| order(child) != 0) {
                ordered.sort_by_cached_key(order);
            }
            for child in ordered {
                self.walk(child, css, flow, depth + 1)?;
            }
            return Ok(());
        }
        for child in element.children() {
            self.walk(child, css, flow, depth + 1)?;
        }
        Ok(())
    }

    /// Closes a block element's content into its box and puts the box in its parent.
    fn finish_box(
        &mut self,
        element: ElementRef<'_>,
        css: &Style,
        modal: bool,
        inner: Flow,
        flow: &mut Flow,
    ) -> Result<()> {
        let el = element.value();
        let tag = el.name();
        let mut taffy_style = style::element(css, &flow.areas, &flow.lines, &mut self.tree.calc);
        if tag == "hr" && css.borders.iter().all(|side| side.cells() == 0) {
            taffy_style.border.top = taffy::LengthPercentage::length(1.0);
        }
        // A frame around an icon would take three rows for the one it is drawn in.
        let small = |side: Option<Option<Length>>| matches!(side.flatten(), Some(Length::Cells(cells)) if cells <= 3);
        let framed_icon = tag == "img" && small(css.picture.width) && small(css.picture.height);
        if framed_icon {
            taffy_style.border = taffy::Rect::length(0.0);
        }
        // A grid without tracks, or a table inside it, lays out its own children.
        if tag == "table" {
            taffy_style.display = taffy::Display::Block;
        }
        let kind = match taffy_style.display {
            taffy::Display::Flex => Kind::Flex,
            taffy::Display::Grid => Kind::Grid,
            _ => Kind::Block,
        };
        // The cascade makes a short flex link plain text; what it said of its middle still holds.
        let centred = css.align_items == crate::css::Align::Center && (css.flex || tag == "a");
        if tag == "button" || centred {
            // Two rows have no middle for one line of text: it would stick to the upper edge.
            if css.height == Some(2) && css.borders.iter().all(|side| side.cells() == 0) {
                taffy_style.min_size.height = taffy::LengthPercentageAuto::auto();
            }
            if matches!(kind, Kind::Block) {
                taffy_style.align_content = taffy::AlignContent::CENTER;
            }
        }
        // A player draws a row; the height its wrappers hold for it would be blank.
        if inner.player {
            taffy_style.min_size.height = taffy::LengthPercentageAuto::auto();
        }
        let mut node = Box_::new(taffy_style, kind);
        node.owners.extend(self.number(element));
        node.decor.longest = inner.longest;
        node.decor.chars = inner.chars;
        flow.player |= inner.player;
        node.decor.action = inner.action || matches!(element.value().name(), "a" | "button");
        flow.action |= node.decor.action;
        // A box narrower than its longest word would run into its neighbour. One as wide as
        // what holds it is not: it keeps the automatic minimum, the width of its content.
        let narrows = |width: Option<Length>| width.is_some_and(|w| w != Length::Percent(100));
        if (narrows(css.width)
            || narrows(css.max_width)
            || matches!(tag, "img" | "video") && self.source.pictures.is_none())
            && css.min_width.is_none_or(|least| least == Length::Cells(0))
            && inner.longest > 0
        {
            // A border box counts its padding and border as part of its width.
            let around = if css.border_box {
                css.padding[1] + css.padding[3] + css.borders[1].cells() + css.borders[3].cells()
            } else {
                0
            };
            let named_icon = matches!(css.width, Some(Length::Cells(n)) if n < inner.longest)
                && node.decor.action
                && inner.spoken > 1
                && inner.chars <= ICON_NAME;
            let content = if named_icon {
                inner.chars.saturating_sub(1).max(inner.longest)
            } else {
                inner.longest
            };
            let least = content + around.min(240);
            node.style.min_size.width = taffy::LengthPercentageAuto::length(least as f32);
            // A box of some size keeps the limit it states and breaks the word instead.
            if let Some(Length::Cells(n)) = css.max_width {
                let limit = if n < 12 { n.max(least) } else { n };
                node.style.max_size.width = taffy::LengthPercentageAuto::length(limit as f32);
                node.style.min_size.width =
                    taffy::LengthPercentageAuto::length(least.min(limit) as f32);
            }
        }
        if !css.invisible {
            node.decor.clips = css.clips;
            node.decor.background = css
                .background
                .as_deref()
                .filter(|color| crate::colors::rgb(color).is_some())
                .map(crate::colors::compact);
            let mut sides = if framed_icon {
                Default::default()
            } else {
                css.borders.clone()
            };
            if tag == "hr" && sides.iter().all(|side| side.cells() == 0) {
                sides[0] = crate::css::BorderSide {
                    style: crate::css::BorderStyle::Solid,
                    color: Some("#808080".into()),
                    ..Default::default()
                };
            }
            // An empty coloured box a few pixels thick is a line, not a stripe of cells.
            let line = (inner.children.is_empty() && !css.positioned_outside_flow)
                .then(|| css.thin.iter().position(|&thin| thin))
                .flatten()
                .filter(|_| sides.iter().all(|side| side.cells() == 0));
            if let (Some(axis), Some(color)) = (line, &node.decor.background) {
                sides[[3, 0][axis]] = crate::css::BorderSide {
                    style: crate::css::BorderStyle::Solid,
                    color: Some(color.clone()),
                    ..Default::default()
                };
                let one = taffy::LengthPercentage::length(1.0);
                let style = &mut node.style;
                if axis == 0 {
                    style.border.left = one;
                    style.size.width = taffy::Dimension::length(1.0);
                } else {
                    style.border.top = one;
                    style.size.height = taffy::Dimension::length(1.0);
                    style.min_size.height = taffy::LengthPercentageAuto::length(1.0);
                }
                style.box_sizing = taffy::BoxSizing::BorderBox;
                node.decor.background = None;
            }
            node.decor.sides = frame(sides, css);
        }
        node.decor.heading = (matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
            || el
                .attr("role")
                .is_some_and(|role| role.eq_ignore_ascii_case("heading")))
            && !matches!(el.attr("role"), Some("presentation" | "none"))
            && el.attr("aria-hidden") != Some("true");
        if !self.has_main
            && !css.invisible
            && (tag == "main"
                || el
                    .attr("role")
                    .is_some_and(|role| role.eq_ignore_ascii_case("main")))
        {
            self.has_main = true;
            node.decor.main = true;
        }
        node.children = inner.children;
        // A positioned button or link takes no track of a row: it gets a line to itself.
        // With neither `top` nor `bottom` a browser leaves it level with the row, at a side.
        node.decor.positioned = css.positioned_outside_flow && (css.has_top || css.has_bottom);
        // Out of the flow it is as wide as what it holds: a row does not squeeze it.
        if css.positioned_outside_flow && !node.decor.positioned && inner.chars <= 30 {
            node.style.flex_shrink = 0.0;
        }
        let column = matches!(
            node.style.flex_direction,
            taffy::FlexDirection::Column | taffy::FlexDirection::ColumnReverse
        );
        // In a column it has one already.
        if node.style.display == taffy::Display::Flex && !column {
            for &child in &node.children {
                let child = &mut self.tree.nodes[child];
                if child.decor.positioned && child.decor.action {
                    child.style.flex_basis = taffy::Dimension::percent(1.0);
                    node.style.flex_wrap = taffy::FlexWrap::Wrap;
                }
            }
        }
        // A grid item as wide as its area is still at least as wide as its words. Taffy
        // takes a percentage to have no width of its own, which `auto` does not.
        if node.style.display == taffy::Display::Grid {
            for &child in &node.children {
                let child = &mut self.tree.nodes[child];
                if !matches!(child.kind, Kind::Block | Kind::Flex | Kind::Grid) {
                    continue;
                }
                let style = &mut child.style;
                if style.size.width == taffy::Dimension::percent(1.0) {
                    style.size.width = taffy::Dimension::auto();
                    style.justify_self = Some(taffy::AlignItems::STRETCH);
                }
                if style.max_size.width == taffy::LengthPercentageAuto::percent(1.0) {
                    style.max_size.width = taffy::LengthPercentageAuto::auto();
                }
            }
        }
        let plain = matches!(
            node.style.display,
            taffy::Display::Block | taffy::Display::FlowRoot
        );
        // Boxes that only sit in a line with each other are a row that wraps.
        if plain
            && node.children.len() > 1
            && node
                .children
                .iter()
                .all(|&child| self.tree.nodes[child].decor.atomic)
        {
            node.style.display = taffy::Display::Flex;
            node.style.flex_wrap = taffy::FlexWrap::Wrap;
            node.style.align_items = taffy::AlignItems::FLEX_START;
            node.kind = Kind::Flex;
        }
        // `::after { clear: both }` is how a box is told to hold its floats.
        if node.style.display == taffy::Display::Block
            && self
                .source
                .sheet
                .generated(element, css, true)
                .is_some_and(|after| after.clear != 0)
        {
            let clearing = taffy::Style {
                display: taffy::Display::Block,
                clear: taffy::Clear::Both,
                ..Default::default()
            };
            node.children
                .push(self.add(Box_::new(clearing, Kind::Block))?);
        }
        // taffy places a cleared box too high when floats leave a box nested inside it, so such
        // a box holds its own floats.
        if node.style.display == taffy::Display::Block
            && css.clear != 0
            && self.floats_in(&node.children)
        {
            node.style.display = taffy::Display::FlowRoot;
        }
        if matches!(tag, "ul" | "ol")
            && !css.no_marker
            && css.padding[3] == 0
            && css.margin[3] == 0
            && element
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(|parent| parent.value().name() == "li")
        {
            node.style.padding.left = taffy::LengthPercentage::length(2.0);
        }
        if css.column_count > 1 && plain && node.style.display != taffy::Display::Flex {
            self.newspaper(&mut node, css.column_count.into())?;
        }
        // What holds a padded box needs room for the padding as well as for the word.
        let beside =
            css.padding[1] + css.padding[3] + css.borders[1].cells() + css.borders[3].cells();
        flow.longest = (flow.longest)
            .max(inner.longest)
            .max((inner.longest + beside).min(WORD_FLOOR));
        flow.chars += inner.chars;
        flow.spoken += inner.spoken;
        flow.earlier = flow.chars;
        // An empty box with nothing to draw takes no room.
        let bare = css.height.is_none()
            && node.decor.sides.is_none()
            && node.decor.background.is_none()
            && css.width.is_none();
        // One laid over the page (the dot of a drawn radio button, a shade) covers nothing here.
        if node.children.is_empty() && (bare || css.positioned_outside_flow && !css.fixed) {
            return Ok(());
        }
        let text = || !crate::html_tree::text(element).trim().is_empty();
        let window = self.source.live
            && modal
            && !css.invisible
            && dialog(element)
            && el.attr("aria-hidden") != Some("true")
            && text();
        if window {
            node.decor.popup = true;
            node.style.max_size.width = taffy::LengthPercentageAuto::length(72.0);
            node.style.margin.left = taffy::LengthPercentageAuto::auto();
            node.style.margin.right = taffy::LengthPercentageAuto::auto();
            node.frame();
        } else if self.pops_over(element, css) && self.overlays.len() < MAX_OVERLAYS && text() {
            node.frame();
            if self.overlay(node, css, flow)? {
                return Ok(());
            }
            return Ok(());
        }
        // A plain box around one box changes nothing and costs a level.
        // (An item of a row or grid is placed by its own box.)
        if !window && !css.fixed && !flow.items && node.is_wrapper() {
            let inside = node.children[0];
            self.tree.nodes[inside].owners.append(&mut node.owners);
            flow.children.push(inside);
            return Ok(());
        }
        // One that is laid over the page is as wide as its words, not as what holds it.
        let painted = node.decor.background.is_some() || node.decor.sides.is_some();
        let badge = css.positioned_outside_flow
            && !css.fixed
            && !window
            && !flow.items
            && css.width.is_none()
            && !(css.has_left && css.has_right)
            && painted
            && !node.decor.action
            && inner.chars > 0;
        let mut node = self.add(node)?;
        if badge {
            let style = taffy::Style {
                display: taffy::Display::Flex,
                justify_content: if css.has_right {
                    taffy::JustifyContent::FLEX_END
                } else {
                    taffy::JustifyContent::FLEX_START
                },
                ..Default::default()
            };
            let mut row = Box_::new(style, Kind::Flex);
            row.children.push(node);
            row.decor.chars = inner.chars;
            row.decor.longest = inner.longest;
            node = self.add(row)?;
        }
        if window {
            // The last one lies on top; an earlier one stays where the page has it.
            if let Some(earlier) = self.window.replace(node) {
                self.tree.nodes[earlier].decor.popup = false;
                flow.children.push(earlier);
            }
        } else if self.is_aside(css) {
            self.stand_beside(node, css, flow)?;
        } else if css.fixed && !inner.action && inner.spoken == 0 && is_wall(element) {
            self.banners.push(node);
        } else if crate::css::Sheet::pins_to_top(css)
            && self.top.len() < 4
            && !holds_dialog(element)
        {
            self.top.push(node);
        } else if css.fixed && css.has_bottom && !css.has_top {
            // A short control at the right edge stays at the bottom of the screen; the rest,
            // such as cookie banners, is simply the end of the page.
            if css.has_right && !css.has_left && crate::css::is_launcher(element) {
                let node = self.launcher(node)?;
                self.pinned.push(node);
            } else {
                self.banners.push(node);
            }
        } else {
            flow.children.push(node);
        }
        Ok(())
    }

    /// A column pinned to the side of the screen for as long as the page is scrolled: the menu
    /// of a manual. The page leaves a margin for it.
    fn is_aside(&self, css: &Style) -> bool {
        let narrow = match css.width {
            Some(Length::Cells(cells)) => cells >= 8 && cells * 100 <= self.width * 45,
            Some(Length::Percent(share)) => (8..=45).contains(&share),
            _ => false,
        };
        let tall = css.screen_high || css.has_top && css.has_bottom;
        css.fixed && narrow && tall && !css.invisible && !self.aside && self.asides.len() < 4
    }

    /// Puts such a column next to what follows it, or next to the text it comes after.
    /// `adapt::unpin` gives it rows of its own if the page left no room.
    fn stand_beside(&mut self, node: usize, css: &Style, flow: &mut Flow) -> Result<()> {
        let mut holder = Box_::new(
            taffy::Style {
                display: taffy::Display::Flex,
                size: taffy::Size {
                    width: taffy::Dimension::percent(1.0),
                    height: taffy::Dimension::length(0.0),
                },
                align_items: taffy::AlignItems::FLEX_START,
                justify_content: if css.has_right && !css.has_left {
                    taffy::JustifyContent::FLEX_END
                } else {
                    taffy::JustifyContent::FLEX_START
                },
                ..Default::default()
            },
            Kind::Flex,
        );
        holder.children.push(node);
        let holder = self.add(holder)?;
        self.asides.push(holder);
        let chars = |&child: &usize| self.tree.nodes[child].decor.chars;
        let text = (0..flow.children.len())
            .max_by_key(|&at| chars(&flow.children[at]))
            .filter(|&at| chars(&flow.children[at]) > 400);
        flow.children
            .insert(text.unwrap_or(flow.children.len()), holder);
        Ok(())
    }

    /// Stands a control that floats in the corner of a window in a row of its own: as wide as
    /// what it says, at the right edge. The rows it takes are lost to the page behind it, so
    /// it does without space or a frame above and below, and without the width of its icon.
    fn launcher(&mut self, node: usize) -> Result<usize> {
        self.tree.nodes[node].style.margin = taffy::Rect::zero();
        let mut inside = vec![node];
        while let Some(index) = inside.pop() {
            let node = &mut self.tree.nodes[index];
            inside.extend_from_slice(&node.children);
            let style = &mut node.style;
            for side in [&mut style.padding.top, &mut style.padding.bottom] {
                *side = taffy::LengthPercentage::length(0.0);
            }
            style.border = taffy::Rect::zero();
            node.decor.sides = None;
            style.size = taffy::Size::auto();
            for limit in [&mut style.min_size, &mut style.max_size] {
                limit.width = taffy::LengthPercentageAuto::auto();
                limit.height = taffy::LengthPercentageAuto::auto();
            }
        }
        let mut row = Box_::new(
            taffy::Style {
                display: taffy::Display::Flex,
                justify_content: taffy::JustifyContent::FLEX_END,
                ..Default::default()
            },
            Kind::Flex,
        );
        row.children.push(node);
        self.add(row)
    }

    /// Where a script wants a box that is measured from the page or the screen. One held at its
    /// bottom as well is a column of the page, not a menu.
    fn spot(&self, css: &Style) -> Option<(f32, f32)> {
        css.spot
            .filter(|_| self.source.live && !css.has_bottom && (css.fixed || self.holders == 0))
    }

    /// A menu, tooltip or small dialog that a page opened over its content.
    fn pops_over(&self, element: ElementRef<'_>, css: &Style) -> bool {
        if self.spot(css).is_some() && !css.invisible {
            return true;
        }
        let popped = element.value().attr("data-metis-popover").is_some();
        self.source.live
            && css.positioned_outside_flow
            && (!css.fixed || popped)
            && !css.invisible
            && (popped
                || matches!(
                    element.value().attr("role"),
                    Some("menu" | "listbox" | "tooltip" | "dialog")
                )
                || css.z_index >= 10
                    && css.has_top
                    && !css.has_bottom
                    && element
                        .descendants()
                        .filter_map(ElementRef::wrap)
                        .filter(|e| matches!(e.value().name(), "a" | "button"))
                        .nth(1)
                        .is_some())
    }

    /// Whether a laid out box puts words, pictures or links on the page.
    fn shows(&self, index: usize) -> bool {
        let node = &self.tree.nodes[index];
        let words = match &node.kind {
            Kind::Inline(inline) => inline.lines.iter().any(|line| {
                !line.boxes.is_empty()
                    || !line.links.is_empty()
                    || line.fragments.iter().any(|f| !f.text.trim().is_empty())
            }),
            _ => false,
        };
        words || node.children.iter().any(|&child| self.shows(child))
    }

    /// Takes the box out of the page: its place is marked, and it is painted there last. One
    /// too tall to be a menu is put back into the page instead.
    fn overlay(&mut self, mut node: Box_, css: &Style, flow: &mut Flow) -> Result<bool> {
        node.style.float = taffy::Float::Left;
        node.style.margin = taffy::Rect::zero();
        let panel = self.add(node)?;
        let holder = taffy::Style {
            display: taffy::Display::FlowRoot,
            ..Default::default()
        };
        let mut root = Box_::new(holder, Kind::Block);
        root.children.push(panel);
        let root = self.add(root)?;
        let width = self.width.saturating_sub(4).clamp(8, 60);
        self.tree.compute(root, width);
        // A hint whose words are still hidden has room around them and nothing to show in it.
        if !self.shows(panel) {
            return Ok(true);
        }
        if self.tree.nodes[panel].layout.size.height > MAX_OVERLAY_ROWS {
            self.tree.nodes[panel].style.float = taffy::Float::None;
            flow.children.push(panel);
            return Ok(false);
        }
        let spot = self.spot(css).map(|(x, y)| {
            let row = if css.fixed { self.source.row } else { 0 };
            ((x / 10.0) as usize, (y / 16.0).round() as usize + row)
        });
        let marker = taffy::Style {
            display: taffy::Display::Block,
            ..Default::default()
        };
        let anchor = self.add(Box_::new(marker, Kind::Block))?;
        flow.children.push(anchor);
        self.overlays.push(Overlay {
            anchor,
            root,
            right: css.has_right && !css.has_left,
            spot,
        });
        Ok(true)
    }

    /// Roughly the rows a box takes: enough to share content between columns.
    fn weight(&self, node: usize) -> usize {
        let node = &self.tree.nodes[node];
        match node.kind {
            Kind::Inline(_) => 1 + node.decor.chars / 40,
            _ => node
                .children
                .iter()
                .map(|&child| self.weight(child))
                .sum::<usize>()
                .max(1),
        }
    }

    /// Shares the children of a `columns` box between that many boxes side by side, in order.
    /// They stack again where the screen is too narrow for them.
    fn newspaper(&mut self, node: &mut Box_, count: usize) -> Result<()> {
        // A lone list or wrapper is what flows into the columns.
        let mut children = node.children.clone();
        while let &[only] = children.as_slice() {
            let inner = &self.tree.nodes[only];
            if inner.style.display != taffy::Display::Block || inner.children.len() < 2 {
                break;
            }
            children.clone_from(&inner.children);
        }
        let count = count.min(children.len());
        if count < 2 {
            return Ok(());
        }
        let weights: Vec<_> = children.iter().map(|&child| self.weight(child)).collect();
        let target = weights.iter().sum::<usize>().div_ceil(count);
        let mut columns: Vec<Vec<usize>> = vec![Vec::new()];
        let mut filled = 0;
        for (&child, &weight) in children.iter().zip(&weights) {
            if filled > 0 && filled + weight / 2 >= target && columns.len() < count {
                columns.push(Vec::new());
                filled = 0;
            }
            filled += weight;
            if let Some(column) = columns.last_mut() {
                column.push(child);
            }
        }
        let width = node.decor.longest.clamp(1, 20) as f32;
        node.children = Vec::new();
        for column in columns {
            let style = taffy::Style {
                display: taffy::Display::Block,
                flex_grow: 1.0,
                flex_basis: taffy::Dimension::length(width),
                ..Default::default()
            };
            let mut wrapper = Box_::new(style, Kind::Block);
            wrapper.children = column;
            node.children.push(self.add(wrapper)?);
        }
        node.style.display = taffy::Display::Flex;
        node.style.flex_direction = taffy::FlexDirection::Row;
        node.style.flex_wrap = taffy::FlexWrap::Wrap;
        node.style.gap.width = taffy::LengthPercentage::length(2.0);
        node.kind = Kind::Flex;
        Ok(())
    }

    fn floats_in(&self, children: &[usize]) -> bool {
        children.iter().any(|&child| {
            let child = &self.tree.nodes[child];
            child.style.float != taffy::Float::None
                || child.style.display == taffy::Display::Block && self.floats_in(&child.children)
        })
    }

    fn generated(
        &mut self,
        element: ElementRef<'_>,
        css: &Style,
        flow: &mut Flow,
        after: bool,
    ) -> Result<()> {
        let Some((text, own)) = generated_content(self.source.sheet, element, css, after) else {
            return Ok(());
        };
        let block = own.block == Some(true);
        if block {
            self.close_run(flow)?;
        }
        if own.margin[3] + own.padding[3] > 0 {
            flow.run.push(Item::Space);
        }
        let text = own.transform.apply(&text).into_owned();
        self.say(flow, &text, &own);
        if own.margin[1] + own.padding[1] > 0 {
            flow.run.push(Item::Space);
        }
        if block {
            self.close_run(flow)?;
        }
        Ok(())
    }

    fn open_form(&mut self, number: usize, css: &Style, flow: &mut Flow) {
        let style = self.paint(css);
        flow.run.push(Item::Marker {
            text: format!("[{number}: open form]"),
            style,
            link: Some(number - 1),
            space_after: false,
        });
        flow.run.push(Item::Break);
    }

    /// The numbers, controls and media an element brings. Returns the name to show for an action
    /// whose content turns out to be empty.
    fn marks<'n>(
        &mut self,
        element: ElementRef<'n>,
        css: &Style,
        flow: &mut Flow,
    ) -> Result<Option<Cow<'n, str>>> {
        let el = element.value();
        let tag = el.name();
        let node_id = || el.attr("data-metis-node-id").and_then(|id| id.parse().ok());
        let plain = |target: &str| Link {
            target: target.into(),
            line: 0,
            form: None,
            node_id: None,
            click_only: false,
            download: None,
            video: None,
        };
        if tag == "form" && !css.invisible && self.page.forms.len() < 64 {
            let labels = self
                .labels
                .get_or_insert_with(|| crate::forms::Labels::new(element));
            let mut form = crate::forms::parse_with(element, labels);
            let base = if form.action.is_empty() {
                self.page.url.as_str()
            } else {
                self.page.base_url.as_str()
            };
            form.supported &= url::Url::parse(base)
                .and_then(|u| u.join(&form.action))
                .is_ok_and(|u| self.source.policy.form(&u));
            let index = self.page.forms.len();
            let mut fields = form.fields.iter().filter(|field| {
                !matches!(
                    field.kind.as_str(),
                    "hidden" | "submit" | "button" | "reset" | "image"
                )
            });
            let sole_field = fields.next().is_some_and(|field| is_written(&field.kind))
                && fields.next().is_none();
            self.page.forms.push(form);
            let number = self.link(Link {
                form: Some(index),
                ..plain(&format!("Form {}", index + 1))
            });
            if sole_field {
                self.form_mark = Some((element.id(), number));
            } else {
                self.open_form(number, css, flow);
            }
        }
        if tag == "li" && !css.no_marker && !css.flex && !css.grid && css.block != Some(false) {
            let number = match css.list_style {
                crate::css::ListStyle::Bullet => 0,
                _ => item_number(element, &mut self.last_item),
            };
            let style = self.paint(css);
            self.pending.push(Item::Marker {
                text: css.list_style.marker(number),
                style,
                link: None,
                space_after: true,
            });
        }
        if tag == "video" {
            self.video(element, css, flow);
        }
        if tag == "img" {
            self.image(element, css, flow);
        }
        if self.source.live
            && !css.invisible
            && el.attr("inert").is_none()
            && matches!(tag, "input" | "textarea" | "select")
            && self.page.controls.len() < 128
            && el.attr("data-metis-node-id").is_some()
            && el.attr("form").is_none()
            && !(tag == "select" && el.attr("multiple").is_some())
            && !element
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(|parent| {
                    matches!(parent.value().name(), "form" | "datalist")
                        || parent.attr("inert").is_some()
                })
        {
            let labels = self
                .labels
                .get_or_insert_with(|| crate::forms::Labels::new(element));
            let field = crate::forms::parse_field(element, labels);
            if field.standalone() && field.admissible() {
                let hint = (tag == "textarea" && field.value.is_empty()).then(|| {
                    el.attr("placeholder")
                        .or_else(|| el.attr("aria-label"))
                        .or_else(|| el.attr("name"))
                        .unwrap_or("textarea")
                });
                self.numbered(
                    Link {
                        node_id: field.node_id,
                        click_only: true,
                        ..plain(&format!("Edit {}", field.kind))
                    },
                    css,
                    "",
                );
                flow.run.append(&mut self.pending);
                if let Some(hint) = hint {
                    self.say(flow, &format!("[{}]", clean(hint, 160)), css);
                }
                self.page.controls.push(field);
            }
        }
        if matches!(tag, "input" | "select") {
            self.control(element, css, flow);
        }
        let disclosure = self.summary_open(element);
        if !css.invisible
            && (disclosure.is_some()
                || tag == "button" && el.attr("disabled").is_none()
                || scripted_control(element, css))
        {
            if let Some(id) = node_id() {
                let (target, mark) = match disclosure {
                    Some(true) => ("Collapse details", "- "),
                    Some(false) => ("Expand details", "+ "),
                    None => ("Button", drawn_state(element)),
                };
                self.numbered(
                    Link {
                        node_id: Some(id),
                        click_only: true,
                        ..plain(target)
                    },
                    css,
                    mark,
                );
                return Ok(self.name(element).or(disclosure.map(|_| "Details".into())));
            }
        }
        if tag == "a" && !css.invisible && !css.preview && !self.is_repeat(element) {
            if let Some(target) = el.attr("href").filter(|s| s.len() <= 8192) {
                let link = Link {
                    target: safe_text(target).replace(['\n', '\t'], ""),
                    node_id: node_id(),
                    download: el.attr("download").map(|name| clean(name, 160)),
                    ..plain("")
                };
                self.numbered(link, css, "");
                // An empty label marks "fall back to the address" when nothing else names it.
                return Ok(self.name(element).or_else(|| {
                    (!css.positioned_outside_flow && el.attr("aria-hidden") != Some("true"))
                        .then_some("".into())
                }));
            }
        }
        Ok(None)
    }

    /// What a link or a button is called when it shows no words: often a tooltip next to it,
    /// kept out of sight until the pointer is over the icon.
    fn name<'n>(&mut self, element: ElementRef<'n>) -> Option<Cow<'n, str>> {
        if let Some(ids) = element.value().attr("aria-labelledby") {
            let names = self.names.get_or_insert_with(|| spoken_names(element));
            let words: Vec<&str> = ids
                .split_whitespace()
                .take(8)
                .filter_map(|id| names.get(id).map(String::as_str))
                .collect();
            if !words.is_empty() {
                return Some(clean(&words.join(" "), 160).into());
            }
        }
        action_label_for(element).map(Cow::from)
    }

    /// A link that needs no number of its own: it repeats the one just before, or is the icon
    /// beside a text link to the same place.
    fn is_repeat(&self, element: ElementRef<'_>) -> bool {
        let repeats = self.page.links.last().is_some_and(|previous| {
            let at = self.linked_at.last().copied().unwrap_or(0);
            self.tree.nodes.len() - at <= NEAR
                && repeats_link(self.source.links, previous, *element)
        });
        repeats || is_icon_twin(self.source.links, *element)
    }

    fn control(&mut self, element: ElementRef<'_>, css: &Style, flow: &mut Flow) {
        let el = element.value();
        if el.name() == "select" {
            return self.say(flow, &format!("[{} ▾]", select_text(element)), css);
        }
        let kind = el.attr("type").unwrap_or("text").to_ascii_lowercase();
        if kind == "hidden" {
            return;
        }
        if let Some(name) = menu_toggle_name(element) {
            // Unchecked is the resting state; an open menu still shows its mark.
            let mark = if el.attr("checked").is_some() {
                "[x]"
            } else {
                ""
            };
            return self.say(flow, &format!("{mark}{}", clean(name, 160)), css);
        }
        let value = el.attr("value").unwrap_or("");
        let display = match kind.as_str() {
            "password" => "••••••••",
            "checkbox" | "radio" => {
                if el.attr("checked").is_some() {
                    "x"
                } else {
                    " "
                }
            }
            "submit" | "button" | "reset" => {
                if value.is_empty() {
                    "Submit"
                } else {
                    value
                }
            }
            _ => {
                if value.is_empty() {
                    el.attr("placeholder")
                        .or_else(|| el.attr("aria-label"))
                        .unwrap_or("____________")
                } else {
                    value
                }
            }
        };
        // Its brackets and value are one unit; a box to tick is never cut in two.
        let style = self.paint(css);
        if is_written(&kind) && !css.invisible {
            // A form with one field needs no words of its own: its number is the field's.
            if let Some((_, number)) = self
                .form_mark
                .take_if(|(form, _)| element.ancestors().any(|up| up.id() == *form))
            {
                self.pending.push(Item::Marker {
                    text: format!("[{number}]"),
                    style,
                    link: Some(number - 1),
                    space_after: false,
                });
            }
        }
        let space = if is_choice(element) {
            WhiteSpace::Preserve
        } else {
            WhiteSpace::PreserveWrap
        };
        self.emit(
            flow,
            Item::Text {
                text: format!("[{}]", clean(display, 240)),
                style,
                space,
            },
        );
    }

    fn image(&mut self, element: ElementRef<'_>, css: &Style, flow: &mut Flow) {
        let el = element.value();
        let mut label = picture_text(el, css, self.source.links).into_owned();
        if repeats_words(element, &label) {
            label = "▪".into();
        }
        let style = self.paint(css);
        // A script shows this one when its file is here, so the file is asked for unseen.
        let awaited = self.source.pictures.is_some() && el.attr("data-metis-load").is_some();
        let source = picture_source(element)
            .filter(|_| (!css.invisible || awaited) && self.page.images.len() < 128);
        let Some(source) = source else {
            return self.say(flow, &label, css);
        };
        let source = safe_text(&source).replace(['\n', '\t'], "");
        let ask = self
            .source
            .pictures
            .as_deref()
            .is_some_and(|known| unmeasured(known, &source, css) || awaited);
        if awaited {
            self.wait_for(el, &source);
        }
        let index = self.page.images.len();
        self.page.images.push(Image {
            target: source.clone(),
            ask,
            label: clean(el.attr("alt").unwrap_or("Image"), 512),
            line: 0,
            column: 0,
            width: 0,
            height: 0,
        });
        if css.invisible {
            flow.run.push(Item::Anchor(Anchor::Image(index)));
            return self.say(flow, &label, css);
        }
        // An icon beside a control's own words says nothing they do not: where it is not drawn,
        // nothing stands for it.
        let drawn = self.source.pictures.as_deref().is_some_and(|known| {
            let page = self.width.max(2);
            ask || picture_cells(known, &self.page.images[index].target, css, None, page).is_some()
        });
        let known = self.source.pictures.as_deref();
        let known = known.and_then(|known| known.get(&self.page.images[index].target));
        if !drawn && (icon_beside_words(element, css) || is_spacer(element, css, known)) {
            flow.run.push(Item::Anchor(Anchor::Image(index)));
            return;
        }
        self.emit(
            flow,
            Item::Picture(std::boxed::Box::new(Picture {
                source,
                size: css.picture,
                max_width: css.max_width,
                label,
                style,
                image: Some(index),
                videos: 0..0,
            })),
        );
    }

    /// The background picture of a box of known size with nothing in it, such as the preview of
    /// a video. Words could not be read over one, so any other box goes without.
    fn backdrop(&mut self, element: ElementRef<'_>, css: &Style, flow: &mut Flow) -> bool {
        let Some(source) = css.backdrop.clone().filter(|_| css.backdrop_fits) else {
            return false;
        };
        let sized = |side: Option<Option<Length>>| matches!(side.flatten(), Some(Length::Cells(_)));
        let (wide, high) = (sized(css.picture.width), sized(css.picture.height));
        let known = wide && high || (wide || high) && css.picture.ratio.is_some();
        let empty = || {
            element.children().all(|child| match child.value() {
                Node::Text(text) => text.trim().is_empty(),
                node => !node.is_element(),
            })
        };
        if css.invisible
            || css.positioned_outside_flow
            || !known
            || self.page.images.len() >= 128
            || !empty()
        {
            return false;
        }
        let source = safe_text(&source).replace(['\n', '\t'], "");
        let shown = self.source.pictures.as_deref().is_some_and(|known| {
            picture_cells(known, &source, css, None, self.width.max(2)).is_some()
        });
        if !shown {
            return false;
        }
        let label = clean(element.value().attr("aria-label").unwrap_or(""), 80);
        let index = self.page.images.len();
        self.page.images.push(Image {
            target: source.clone(),
            ask: false,
            label: if label.is_empty() {
                "Image".into()
            } else {
                label.clone()
            },
            line: 0,
            column: 0,
            width: 0,
            height: 0,
        });
        let style = self.paint(css);
        self.emit(
            flow,
            Item::Picture(std::boxed::Box::new(Picture {
                source,
                size: css.picture,
                max_width: css.max_width,
                label,
                style,
                image: Some(index),
                videos: 0..0,
            })),
        );
        true
    }

    /// A drawing that is part of the page, such as most logos. False when it is left to its
    /// words, as before: too small, too complicated, or no pictures are shown.
    fn drawing(&mut self, element: ElementRef<'_>, css: &Style, flow: &mut Flow) -> bool {
        let Some(known) = self.source.pictures.clone() else {
            return false;
        };
        if css.invisible || self.page.images.len() >= 128 || !drawing::worth_drawing(css) {
            return false;
        }
        let parts = match &self.parts {
            Some(parts) => parts.clone(),
            None => {
                let parts = Rc::new(drawing::parts(element));
                self.parts = Some(parts.clone());
                parts
            }
        };
        let source = drawing::address(element, css, &parts, |child, parent| {
            self.own_style(child, parent)
        });
        let Some(source) = source.filter(|source| self.drawn + source.len() <= drawing::ALL) else {
            return false;
        };
        if picture_cells(&known, &source, css, None, self.width.max(2)).is_none() {
            return false;
        }
        self.drawn += source.len();
        let label = element
            .value()
            .attr("aria-label")
            .or_else(|| drawn_name(element))
            .map(str::to_owned)
            .or_else(|| {
                let control = control_of(element)?;
                let name = control.value().attr("aria-label").unwrap_or("");
                Some(painted_label(name, *control))
            })
            .unwrap_or_default();
        let label = clean(&label, 80);
        let index = self.page.images.len();
        self.page.images.push(Image {
            target: source.clone(),
            ask: false,
            label: if label.is_empty() {
                drawing::UNNAMED.into()
            } else {
                label.clone()
            },
            line: 0,
            column: 0,
            width: 0,
            height: 0,
        });
        let style = self.paint(css);
        self.emit(
            flow,
            Item::Picture(std::boxed::Box::new(Picture {
                source,
                size: css.picture,
                max_width: css.max_width,
                label,
                style,
                image: Some(index),
                videos: 0..0,
            })),
        );
        true
    }

    fn wait_for(&mut self, el: &scraper::node::Element, source: &str) {
        let node = el.attr("data-metis-node-id").and_then(|id| id.parse().ok());
        self.page
            .awaited
            .extend(node.map(|node| (node, source.to_owned())));
    }

    /// A player: its title, and where pictures can be drawn a box with a number to start it.
    fn video(&mut self, element: ElementRef<'_>, css: &Style, flow: &mut Flow) {
        let el = element.value();
        let sources: Vec<&str> = match el.attr("src") {
            Some(source) => vec![source],
            None => element
                .children()
                .filter_map(ElementRef::wrap)
                .filter(|child| {
                    child.value().name() == "source"
                        && self.source.sheet.matches_media(child.value().attr("media"))
                        && child.value().attr("type").is_none_or(|hint| {
                            let mime = hint.split(';').next().unwrap_or("").trim();
                            mime.is_empty()
                                || mime
                                    .get(..6)
                                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("video/"))
                                || mime.eq_ignore_ascii_case("application/ogg")
                        })
                })
                .filter_map(|child| child.value().attr("src"))
                .filter(|source| source.len() <= 8192 && !source.trim().is_empty())
                .take(4)
                .collect(),
        };
        let title = el.attr("title").filter(|text| !text.trim().is_empty());
        let label = clean(
            el.attr("title")
                .or_else(|| el.attr("aria-label"))
                .unwrap_or("Video"),
            512,
        );
        let sources: Vec<String> = sources
            .into_iter()
            .filter(|source| !source.trim().is_empty() && source.len() <= 8192)
            .take(if css.invisible {
                0
            } else {
                32usize.saturating_sub(self.page.videos.len())
            })
            .map(|source| safe_text(source).replace(['\n', '\t'], ""))
            .collect();
        let first = self.page.videos.len();
        for target in &sources {
            self.page.videos.push(Video {
                target: target.clone(),
                label: label.clone(),
                line: 0,
                column: 0,
                width: 0,
                height: 0,
            });
        }
        flow.player |= !css.invisible;
        let videos = first..self.page.videos.len();
        let text = title.unwrap_or("[video]").to_owned();
        if self.source.pictures.is_none() || sources.is_empty() {
            flow.run
                .extend(videos.map(|i| Item::Anchor(Anchor::Video(i))));
            return self.say(flow, &text, css);
        }
        self.numbered(
            Link {
                target: "Play video".into(),
                line: 0,
                form: None,
                node_id: None,
                click_only: true,
                download: None,
                video: Some(first),
            },
            css,
            "",
        );
        let mut size = css.picture;
        size.ratio.get_or_insert(16.0 / 9.0);
        if size.width.flatten().is_none() && size.height.flatten().is_none() {
            size.width = Some(Some(Length::Cells(32)));
        }
        let poster = el
            .attr("poster")
            .filter(|poster| !poster.trim().is_empty() && poster.len() <= 131_072)
            .map(|poster| safe_text(poster).replace(['\n', '\t'], ""));
        let image = poster
            .filter(|_| self.page.images.len() < 128)
            .map(|target| {
                self.page.images.push(Image {
                    target,
                    ask: false,
                    label: label.clone(),
                    line: 0,
                    column: 0,
                    width: 0,
                    height: 0,
                });
                self.page.images.len() - 1
            });
        let style = self.paint(css);
        self.emit(
            flow,
            Item::Picture(std::boxed::Box::new(Picture {
                // The player keeps its own proportions whatever the poster has.
                source: String::new(),
                size,
                max_width: css.max_width,
                label: format!("▶ {}", title.unwrap_or("Video")),
                style,
                image,
                videos,
            })),
        );
    }

    /// `10<sup>5</sup>` must not read as 105. Notes and ordinals stay as they are.
    fn exponent(&mut self, element: ElementRef<'_>, css: &Style, flow: &mut Flow) -> bool {
        let text = crate::html_tree::text(element);
        let text = text.trim();
        let follows = matches!(
            flow.run.last(),
            Some(Item::Text { text, .. })
                if text.ends_with(|c: char| c.is_alphanumeric() || matches!(c, ')' | ']'))
        );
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
            return false;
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
        self.say(flow, &small.unwrap_or_else(|| format!("^{text}")), css);
        true
    }

    /// `<progress>` and `<meter>`; their own text is for browsers without them.
    fn bar(&mut self, element: ElementRef<'_>, css: &Style, flow: &mut Flow) -> bool {
        let number = |name: &str| {
            let value = element.value().attr(name)?.trim().parse::<f64>().ok()?;
            value.is_finite().then_some(value)
        };
        let Some(value) = number("value") else {
            return false;
        };
        let low = if element.value().name() == "meter" {
            number("min").unwrap_or(0.0)
        } else {
            0.0
        };
        let high = number("max").unwrap_or(1.0);
        if css.invisible || high <= low {
            return false;
        }
        let share = ((value - low) / (high - low)).clamp(0.0, 1.0);
        let full = (share * 10.0).round() as usize;
        let text = format!(
            "[{}{}] {:.0}%",
            "#".repeat(full),
            "-".repeat(10 - full),
            share * 100.0
        );
        self.say(flow, &text, css);
        true
    }

    /// A frame's own document is not loaded into the page. It becomes a link that opens the
    /// document as a page of its own; one written into the page (`srcdoc`) shows its text.
    fn frame(&mut self, element: ElementRef<'_>, parent: &Style, flow: &mut Flow) -> Result<()> {
        let el = element.value();
        let css = self.own_style(element, parent);
        // Pages use hidden and one-pixel frames for messaging and measurement.
        let tiny = |name: &str| {
            el.attr(name)
                .and_then(|size| size.trim().trim_end_matches("px").parse::<u32>().ok())
                .is_some_and(|size| size < 10)
        };
        if css.hidden
            || css.invisible
            || css.positioned_outside_flow
            || css.height == Some(0)
            || tiny("width")
            || tiny("height")
            || el.attr("aria-hidden") == Some("true")
        {
            return Ok(());
        }
        if let Some(html) = el.attr("srcdoc") {
            return self.written_frame(html, &css, flow);
        }
        let Some(target) = el
            .attr("src")
            .filter(|source| !source.trim().is_empty() && source.len() <= 8192)
            .and_then(|source| url::Url::parse(&self.page.base_url).ok()?.join(source).ok())
            .filter(|url| {
                matches!(url.scheme(), "http" | "https")
                    && url.as_str().len() <= 8192
                    && self.source.policy.frame(url)
            })
        else {
            return Ok(());
        };
        let name = [el.attr("title"), el.attr("aria-label")]
            .into_iter()
            .flatten()
            .map(|text| {
                safe_text(text)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .find(|text| !text.is_empty())
            .map(|text| text.chars().take(80).collect::<String>() + " · ")
            .unwrap_or_default();
        self.close_run(flow)?;
        self.numbered(
            Link {
                target: target.to_string(),
                line: 0,
                form: None,
                node_id: None,
                click_only: false,
                download: None,
                video: None,
            },
            &css,
            "",
        );
        let host = safe_text(target.host_str().unwrap_or_default());
        self.say(flow, &format!("Open frame: {name}{host}"), &css);
        self.close_run(flow)
    }

    /// A frame written into the page shows its text. Nothing in it can be used, so its
    /// links carry no numbers, and frames written inside it are left alone.
    fn written_frame(&mut self, html: &str, css: &Style, flow: &mut Flow) -> Result<()> {
        const BYTES: usize = 65_536;
        const LINES: usize = 200;
        if html.len() > BYTES || self.written_frames >= 4 || INSIDE_FRAME.replace(true) {
            return Ok(());
        }
        self.written_frames += 1;
        let page = super::super::document::render_with_policy(
            html.as_bytes(),
            self.width.max(8),
            &Default::default(),
            &self.page.url,
            &self.page.policies,
        );
        INSIDE_FRAME.set(false);
        // A frame that cannot be laid out must not take the page with it.
        let Ok(mut page) = page else { return Ok(()) };
        for (index, link) in page.links.iter().enumerate() {
            if let Some(line) = page.lines.get_mut(link.line) {
                for marker in [
                    format!("[{}]", index + 1),
                    format!("[{}: open form]", index + 1),
                ] {
                    *line = line.replacen(&marker, "", 1);
                }
            }
        }
        let text = page
            .lines
            .iter()
            .take(LINES)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        if text.trim().is_empty() {
            return Ok(());
        }
        let style = self.paint(css);
        self.close_run(flow)?;
        flow.run.push(Item::Text {
            text,
            style,
            space: WhiteSpace::Preserve,
        });
        flow.chars += 40;
        self.close_run(flow)
    }

    /// The rows and cells of a table as a grid, so that columns line up.
    fn table(
        &mut self,
        table: ElementRef<'_>,
        css: &Style,
        flow: &mut Flow,
        depth: usize,
    ) -> Result<()> {
        let mut rows: Vec<(ElementRef<'_>, std::boxed::Box<Style>)> = Vec::new();
        let mut parts: Vec<_> = table.children().filter_map(ElementRef::wrap).collect();
        // A footer comes last wherever the markup has it.
        parts.sort_by_key(|part| match part.value().name() {
            "caption" => 0,
            "thead" => 1,
            "tfoot" => 3,
            _ => 2,
        });
        for part in parts {
            match part.value().name() {
                "tr" => {
                    let style = self.own_style(part, css);
                    rows.push((part, style));
                }
                "thead" | "tbody" | "tfoot" => {
                    let group = self.own_style(part, css);
                    if !group.hidden {
                        for row in part.children().filter_map(ElementRef::wrap) {
                            if row.value().name() == "tr" {
                                let style = self.own_style(row, &group);
                                rows.push((row, style));
                            }
                        }
                    }
                }
                "colgroup" | "col" => {}
                _ => self.walk(*part, css, flow, depth + 1)?,
            }
        }
        self.close_run(flow)?;
        rows.retain(|(_, style)| !style.hidden);
        rows.truncate(MAX_ROWS);
        // Rows each column is still taken for by a cell from above.
        let mut taken: Vec<usize> = Vec::new();
        let mut cells = Vec::new();
        let mut columns = 0;
        for (index, (row, row_style)) in rows.iter().enumerate() {
            let mut column = 0;
            for cell in row.children().filter_map(ElementRef::wrap) {
                if !matches!(cell.value().name(), "td" | "th") {
                    continue;
                }
                let mut style = self.own_style(cell, row_style);
                if style.hidden {
                    continue;
                }
                while taken.get(column).is_some_and(|&rows| rows > 0) {
                    column += 1;
                }
                let span = |name: &str, most: usize| {
                    cell.value()
                        .attr(name)
                        .and_then(|n| n.trim().parse::<usize>().ok())
                        .unwrap_or(1)
                        .clamp(1, most)
                };
                let wide = span("colspan", MAX_COLUMNS);
                let high = span("rowspan", 200);
                if column + wide > MAX_COLUMNS {
                    break;
                }
                taken.resize(taken.len().max(column + wide), 0);
                taken[column..column + wide].fill(high);
                if style.background.is_none() {
                    style.background.clone_from(&row_style.background);
                }
                match cell.value().attr("align") {
                    Some("center") => style.text_align = 1,
                    Some("right") => style.text_align = 2,
                    Some("left") => style.text_align = 0,
                    _ => {}
                }
                let mut inner = Flow::new(&style);
                self.content(cell, &style, &mut inner, depth + 1)?;
                self.close_run(&mut inner)?;
                inner.owner = self.number(cell);
                cells.push((index, column, wide, high, style, inner));
                column += wide;
                columns = columns.max(column);
            }
            taken
                .iter_mut()
                .for_each(|rows| *rows = rows.saturating_sub(1));
        }
        if cells.is_empty() {
            return Ok(());
        }
        // A table used to arrange a page has no columns worth ruling.
        let presentation = table.value().attr("role") == Some("presentation")
            || table.value().attr("border") == Some("0")
            || table.value().attr("cellspacing") == Some("0")
                && table.value().attr("cellpadding") == Some("0");
        let divided = !presentation && columns > 1;
        // The first row, and nothing below it, sizes the columns of a fixed table.
        let fixed = css.fixed_columns && css.width.is_some();
        let mut stated = vec![None; columns];
        for (_, column, wide, _, style, _) in cells.iter().filter(|cell| cell.0 == 0) {
            for part in stated.iter_mut().skip(*column).take(*wide) {
                *part = match style.width {
                    Some(Length::Percent(share)) => Some(Length::Percent(share / *wide)),
                    Some(Length::Cells(cells)) if *wide == 1 => Some(Length::Cells(cells)),
                    _ => None,
                };
            }
        }
        let mut shares = vec![None; columns];
        for (_, column, wide, _, style, _) in &cells {
            if let (1, Some(Length::Percent(share))) = (*wide, style.width) {
                shares[*column] = Some(share.min(100) as f32 / 100.0);
            }
        }
        let shared = shares.iter().any(Option::is_some);
        let mut grid = Box_::new(
            taffy::Style {
                display: taffy::Display::Grid,
                grid_template_columns: if fixed {
                    fixed_tracks(&stated)
                } else {
                    shares
                        .iter()
                        .map(|share| {
                            taffy::GridTemplateComponent::Single(match share {
                                Some(share) => taffy::prelude::minmax(
                                    taffy::MinTrackSizingFunction::auto(),
                                    taffy::MaxTrackSizingFunction::percent(*share),
                                ),
                                None => taffy::prelude::auto(),
                            })
                        })
                        .collect()
                },
                gap: taffy::Size {
                    width: taffy::LengthPercentage::length(if divided { 3.0 } else { 1.0 }),
                    height: taffy::LengthPercentage::length(0.0),
                },
                // A table is as wide as its content unless it says otherwise.
                justify_content: if css.width.is_some() || shared {
                    taffy::AlignContent::STRETCH
                } else {
                    taffy::AlignContent::START
                },
                align_items: taffy::AlignItems::STRETCH,
                ..Default::default()
            },
            Kind::Grid,
        );
        for (row, column, wide, high, style, inner) in cells {
            let mut cell_style = style.clone();
            // The grid gives the width; only a narrow cell (a number, an icon) asks for its own,
            // and, as in a browser, never one narrower than the longest word in it.
            cell_style.width = style.width.and_then(|width| match width {
                Length::Cells(cells @ 1..=8) => {
                    let around = style.padding[1] + style.padding[3];
                    Some(Length::Cells(cells.max(inner.longest + around.min(8))))
                }
                _ => None,
            });
            cell_style.max_width = None;
            cell_style.min_width = None;
            cell_style.margin = [0; 4];
            cell_style.fixed = false;
            cell_style.align_items = Align::Stretch;
            let mut node_style = style::element(&cell_style, &[], &[], &mut self.tree.calc);
            node_style.display = taffy::Display::Block;
            node_style.grid_row = taffy::Line {
                start: taffy::prelude::line((row + 1) as i16),
                end: taffy::prelude::span(high as u16),
            };
            node_style.grid_column = taffy::Line {
                start: taffy::prelude::line((column + 1) as i16),
                end: taffy::prelude::span(wide as u16),
            };
            let mut node = Box_::new(node_style, Kind::Block);
            node.decor.longest = inner.longest;
            node.decor.chars = inner.chars;
            if !style.invisible {
                node.decor.background = style
                    .background
                    .as_deref()
                    .filter(|color| crate::colors::rgb(color).is_some())
                    .map(crate::colors::compact);
                node.decor.sides = frame(style.borders.clone(), &style);
            }
            node.owners.extend(inner.owner);
            node.children = inner.children;
            if let Some(&first) = node.children.first() {
                self.tree.nodes[first].style.margin.top = taffy::LengthPercentageAuto::length(0.0);
            }
            if let Some(&last) = node.children.last() {
                self.tree.nodes[last].style.margin.bottom =
                    taffy::LengthPercentageAuto::length(0.0);
            }
            flow.longest = flow.longest.max(inner.longest);
            flow.chars += inner.chars;
            flow.spoken += inner.spoken;
            flow.earlier = flow.chars;
            let node = self.add(node)?;
            grid.children.push(node);
        }
        grid.decor.divided = divided;
        let grid = self.add(grid)?;
        flow.children.push(grid);
        Ok(())
    }
}

/// The columns of a table with `table-layout: fixed`: what is stated for each, and equal parts
/// of the rest for the others. What a cell holds never widens its column.
fn fixed_tracks(stated: &[Option<Length>]) -> Vec<taffy::GridTemplateComponent<String>> {
    let share = |length: &Option<Length>| match length {
        Some(Length::Percent(share)) => (*share).clamp(1, 100) as f32,
        _ => 0.0,
    };
    let taken: f32 = stated.iter().map(share).sum();
    let open = stated
        .iter()
        .filter(|length| length.is_none())
        .count()
        .max(1);
    let rest = ((100.0 - taken) / open as f32).max(5.0);
    stated
        .iter()
        .map(|length| {
            let most = match length {
                Some(Length::Cells(cells)) => {
                    taffy::MaxTrackSizingFunction::length((*cells).max(1) as f32)
                }
                Some(Length::Percent(_)) => taffy::MaxTrackSizingFunction::fr(share(length)),
                _ => taffy::MaxTrackSizingFunction::fr(rest),
            };
            taffy::GridTemplateComponent::Single(taffy::prelude::minmax(
                taffy::MinTrackSizingFunction::length(0.0),
                most,
            ))
        })
        .collect()
}

/// A field one line of text goes into.
fn is_written(kind: &str) -> bool {
    matches!(
        kind,
        "text" | "search" | "email" | "tel" | "url" | "password" | "number"
    )
}

fn is_choice(input: ElementRef<'_>) -> bool {
    let el = input.value();
    el.name() == "input"
        && el.attr("type").is_some_and(|kind| {
            kind.eq_ignore_ascii_case("checkbox") || kind.eq_ignore_ascii_case("radio")
        })
}

/// The words of every element that a link or a button of the page is named by.
fn spoken_names(element: ElementRef<'_>) -> HashMap<String, String> {
    let root = element
        .ancestors()
        .filter_map(ElementRef::wrap)
        .last()
        .unwrap_or(element);
    let elements = || root.descendants().filter_map(ElementRef::wrap);
    let wanted: HashSet<&str> = elements()
        .filter(|e| {
            matches!(e.value().name(), "a" | "button" | "summary")
                || e.value().attr("data-metis-click").is_some()
        })
        .filter_map(|e| e.value().attr("aria-labelledby"))
        .flat_map(|ids| ids.split_whitespace().take(8))
        .take(1024)
        .collect();
    let mut names = HashMap::new();
    for named in elements() {
        let Some(id) = named.value().attr("id").filter(|id| wanted.contains(id)) else {
            continue;
        };
        let words: String = named
            .descendants()
            .take(256)
            .filter_map(|node| node.value().as_text())
            .flat_map(|text| text.chars())
            .take(640)
            .collect();
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        if !words.is_empty() {
            names.entry(id.to_owned()).or_insert(words);
        }
    }
    names
}

/// The box that an empty link is laid over, when that box already says the link's name: naming
/// the link too would print a headline twice. Also whether those words are still to come.
fn covered_card(link: ElementRef<'_>, name: &str) -> Option<(ego_tree::NodeId, bool)> {
    let card = link.parent().and_then(ElementRef::wrap)?;
    // Without spaces: the words of two boxes that follow each other have none between them.
    let bare = |text: &str| -> String {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .take(20_000)
            .flat_map(char::to_lowercase)
            .collect()
    };
    let name = bare(name);
    let says = |text: &str| !name.is_empty() && bare(text).contains(&name);
    let ahead: String = link
        .next_siblings()
        .filter_map(ElementRef::wrap)
        .map(crate::html_tree::text)
        .collect();
    if says(&ahead) {
        return Some((card.id(), true));
    }
    says(&crate::html_tree::text(card)).then(|| (card.id(), false))
}
