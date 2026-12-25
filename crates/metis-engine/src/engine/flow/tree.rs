//! The boxes of a page as a tree taffy can lay out.
use super::inline::{self, Inline};
use super::style::Calc;
use crate::css::BorderSide;
use taffy::{
    compute_block_layout, compute_cached_layout, compute_flexbox_layout, compute_grid_layout,
    compute_root_layout, round_layout, AvailableSpace, BlockContext, Cache, CacheTree, CalcHandle,
    Layout, LayoutInput, LayoutOutput, NodeId, Size, Style,
};

#[derive(Default)]
pub(super) enum Kind {
    #[default]
    Block,
    Flex,
    Grid,
    /// A run of text, markers and pictures, broken into lines.
    Inline(Box<Inline>),
}

/// What a box paints and tells the page besides its text.
#[derive(Default)]
pub(super) struct Decor {
    pub(super) background: Option<String>,
    pub(super) sides: Option<Box<[BorderSide; 4]>>,
    pub(super) heading: bool,
    pub(super) main: bool,
    /// The window in front of the page.
    pub(super) popup: bool,
    /// The widest word in it, and how much text it holds: what it needs to stay readable.
    pub(super) longest: usize,
    pub(super) chars: usize,
    /// It holds a link or a button: its words are an action of their own.
    pub(super) action: bool,
    /// A table of data: a rule is drawn between its columns.
    pub(super) divided: bool,
    /// An inline box with blocks inside: it sits beside its neighbours as one piece.
    pub(super) atomic: bool,
    /// `overflow: hidden`: what lies past its sides is not shown.
    pub(super) clips: bool,
    /// Placed by `position`, outside the flow a browser would give its neighbours.
    pub(super) positioned: bool,
}

pub(super) struct Node {
    pub(super) style: Style<String>,
    pub(super) kind: Kind,
    pub(super) children: Vec<usize>,
    pub(super) decor: Decor,
    /// Numbers of the elements this is the box of: more than one where boxes that only wrap
    /// another were left out.
    pub(super) owners: Vec<u32>,
    cache: Cache,
    unrounded: Layout,
    pub(super) layout: Layout,
}

impl Node {
    /// A block with one child and nothing of its own to place or paint.
    pub(super) fn is_wrapper(&self) -> bool {
        let style = &self.style;
        let zero = taffy::LengthPercentage::length(0.0);
        let free = taffy::LengthPercentageAuto::auto();
        self.children.len() == 1
            && matches!(self.kind, Kind::Block)
            && style.display == taffy::Display::Block
            && style.padding == taffy::Rect::zero()
            && style.border == taffy::Rect::zero()
            && style.margin == taffy::Rect::zero()
            && style.size == taffy::Size::auto()
            && style.min_size.width == free
            && style.min_size.height == free
            && style.max_size.width == free
            && style.max_size.height == free
            && style.float == taffy::Float::None
            && style.clear == taffy::Clear::None
            && style.gap.width == zero
            && style.grid_row == taffy::Style::<String>::default().grid_row
            && style.grid_column == taffy::Style::<String>::default().grid_column
            && self.decor.background.is_none()
            && self.decor.sides.is_none()
            && !self.decor.heading
            && !self.decor.main
    }

    /// A thin grey frame, for a box that lies over others and has none.
    pub(super) fn frame(&mut self) {
        if self.decor.sides.is_some() {
            return;
        }
        let side = crate::css::BorderSide {
            style: crate::css::BorderStyle::Solid,
            color: Some("#808080".into()),
            ..Default::default()
        };
        self.decor.sides = Some(Box::new([side.clone(), side.clone(), side.clone(), side]));
        let cell = taffy::LengthPercentage::length(1.0);
        self.style.border = taffy::Rect {
            left: cell,
            right: cell,
            top: cell,
            bottom: cell,
        };
    }

    pub(super) fn new(style: Style<String>, kind: Kind) -> Self {
        Self {
            style,
            kind,
            children: Vec::new(),
            decor: Decor::default(),
            owners: Vec::new(),
            cache: Cache::new(),
            unrounded: Layout::with_order(0),
            layout: Layout::with_order(0),
        }
    }
}

#[derive(Default)]
pub(super) struct Tree {
    pub(super) nodes: Vec<Node>,
    pub(super) calc: Calc,
}

impl Tree {
    /// Places every box. `width` is the terminal's.
    pub(super) fn compute(&mut self, root: usize, width: usize) {
        for node in &mut self.nodes {
            node.cache.clear();
        }
        let available = Size {
            width: AvailableSpace::Definite(width as f32),
            height: AvailableSpace::MaxContent,
        };
        compute_root_layout(self, NodeId::from(root), available);
        // A label centred beside two lines of text belongs to the first of them.
        for node in &mut self.nodes {
            let row = &mut node.unrounded.location.y;
            if (row.rem_euclid(1.0) - 0.5).abs() < 0.001 {
                *row -= 0.01;
            }
        }
        round_layout(self, NodeId::from(root));
    }

    fn node(&self, id: NodeId) -> &Node {
        &self.nodes[usize::from(id)]
    }

    fn dispatch(
        &mut self,
        id: NodeId,
        inputs: LayoutInput,
        context: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        // Lines beside floats depend on where the floats are, which the cache does not know.
        let floats = context.as_ref().is_some_and(|context| context.has_floats());
        if floats && matches!(self.node(id).kind, Kind::Inline(_)) {
            return inline::layout(self, usize::from(id), inputs, context);
        }
        compute_cached_layout(self, id, inputs, |tree, id, inputs| {
            match tree.node(id).kind {
                Kind::Block => compute_block_layout(tree, id, inputs, context),
                Kind::Flex => compute_flexbox_layout(tree, id, inputs),
                Kind::Grid => compute_grid_layout(tree, id, inputs),
                Kind::Inline(_) => inline::layout(tree, usize::from(id), inputs, context),
            }
        })
    }
}

pub(super) struct ChildIds<'a>(std::slice::Iter<'a, usize>);
impl Iterator for ChildIds<'_> {
    type Item = NodeId;
    fn next(&mut self) -> Option<NodeId> {
        self.0.next().copied().map(NodeId::from)
    }
}

impl taffy::TraversePartialTree for Tree {
    type ChildIter<'a> = ChildIds<'a>;
    fn child_ids(&self, id: NodeId) -> ChildIds<'_> {
        ChildIds(self.node(id).children.iter())
    }
    fn child_count(&self, id: NodeId) -> usize {
        self.node(id).children.len()
    }
    fn get_child_id(&self, id: NodeId, index: usize) -> NodeId {
        NodeId::from(self.node(id).children[index])
    }
}
impl taffy::TraverseTree for Tree {}

impl taffy::LayoutPartialTree for Tree {
    type CustomIdent = String;
    type CoreContainerStyle<'a> = &'a Style<String>;
    fn get_core_container_style(&self, id: NodeId) -> &Style<String> {
        &self.node(id).style
    }
    fn set_unrounded_layout(&mut self, id: NodeId, layout: &Layout) {
        self.nodes[usize::from(id)].unrounded = *layout;
    }
    fn resolve_calc_value(&self, handle: CalcHandle, basis: f32) -> f32 {
        self.calc.resolve(handle, basis)
    }
    fn compute_child_layout(&mut self, id: NodeId, inputs: LayoutInput) -> LayoutOutput {
        self.dispatch(id, inputs, None)
    }
}

impl taffy::LayoutContainingBlock for Tree {
    type OofItemStyle<'a> = &'a Style<String>;
    fn get_oof_item_style(&self, id: NodeId) -> &Style<String> {
        &self.node(id).style
    }
    fn clear_hoisted_children(&mut self, _: NodeId) {}
    fn add_hoisted_children(&mut self, _: NodeId, _: &[NodeId]) {}
}

impl CacheTree for Tree {
    fn cache_get(&self, id: NodeId, inputs: &LayoutInput) -> Option<LayoutOutput> {
        self.node(id).cache.get(inputs)
    }
    fn cache_store(&mut self, id: NodeId, inputs: &LayoutInput, output: LayoutOutput) {
        self.nodes[usize::from(id)].cache.store(inputs, output);
    }
    fn cache_clear(&mut self, id: NodeId) {
        self.nodes[usize::from(id)].cache.clear();
    }
}

impl taffy::LayoutBlockContainer for Tree {
    type BlockContainerStyle<'a> = &'a Style<String>;
    type BlockItemStyle<'a> = &'a Style<String>;
    fn get_block_container_style(&self, id: NodeId) -> &Style<String> {
        &self.node(id).style
    }
    fn get_block_child_style(&self, id: NodeId) -> &Style<String> {
        &self.node(id).style
    }
    fn compute_block_child_layout(
        &mut self,
        id: NodeId,
        inputs: LayoutInput,
        context: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        self.dispatch(id, inputs, context)
    }
}

impl taffy::LayoutFlexboxContainer for Tree {
    type FlexboxContainerStyle<'a> = &'a Style<String>;
    type FlexboxItemStyle<'a> = &'a Style<String>;
    fn get_flexbox_container_style(&self, id: NodeId) -> &Style<String> {
        &self.node(id).style
    }
    fn get_flexbox_child_style(&self, id: NodeId) -> &Style<String> {
        &self.node(id).style
    }
}

impl taffy::LayoutGridContainer for Tree {
    type GridContainerStyle<'a> = &'a Style<String>;
    type GridItemStyle<'a> = &'a Style<String>;
    fn get_grid_container_style(&self, id: NodeId) -> &Style<String> {
        &self.node(id).style
    }
    fn get_grid_child_style(&self, id: NodeId) -> &Style<String> {
        &self.node(id).style
    }
}

impl taffy::RoundTree for Tree {
    fn get_unrounded_layout(&self, id: NodeId) -> Layout {
        self.node(id).unrounded
    }
    fn set_final_layout(&mut self, id: NodeId, layout: &Layout) {
        self.nodes[usize::from(id)].layout = *layout;
    }
    fn is_out_of_flow(&self, _: NodeId) -> bool {
        false
    }
    fn hoisted_child_count(&self, _: NodeId) -> usize {
        0
    }
    fn get_hoisted_child_id(&self, _: NodeId, _: usize) -> NodeId {
        unreachable!("no box is taken out of the flow yet")
    }
}
