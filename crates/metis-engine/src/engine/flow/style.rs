//! `css::Style` to `taffy::Style`. One unit of layout is one terminal cell: a column wide,
//! a row tall.
use crate::css::{Align, Justify, Length, Style, Track};
use taffy::prelude::*;
use taffy::{CalcHandle, Clear, Float};

/// Rows a pixel height may reserve. A terminal screen is short, and a box sized for a picture
/// or a banner in pixels is otherwise mostly empty rows.
const MAX_MIN_HEIGHT: usize = 8;

/// `calc()` terms that taffy resolves through the tree: a percentage and a number of cells.
#[derive(Default)]
pub(super) struct Calc(Vec<(f32, f32)>);

impl Calc {
    fn handle(&mut self, percent: i32, cells: i32) -> CalcHandle {
        self.0.push((percent as f32 / 100.0, cells as f32));
        // A handle is any non-zero integer with its low three bits clear.
        CalcHandle::from_bits((self.0.len() as u64) << 3)
    }
    pub(super) fn resolve(&self, handle: CalcHandle, basis: f32) -> f32 {
        let index = (handle.to_bits() >> 3).wrapping_sub(1) as usize;
        self.0.get(index).map_or(0.0, |(share, cells)| {
            (basis * share + cells).clamp(0.0, 100_000.0)
        })
    }
    fn dimension(&mut self, length: Length) -> Dimension {
        match length {
            Length::Cells(n) => Dimension::length(n as f32),
            Length::Percent(p) => Dimension::percent(p as f32 / 100.0),
            Length::Mixed { percent, cells } => Dimension::calc(self.handle(percent, cells)),
        }
    }
    fn limit(&mut self, length: Length) -> LengthPercentageAuto {
        match length {
            Length::Cells(n) => LengthPercentageAuto::length(n as f32),
            Length::Percent(p) => LengthPercentageAuto::percent(p as f32 / 100.0),
            Length::Mixed { percent, cells } => {
                LengthPercentageAuto::calc(self.handle(percent, cells))
            }
        }
    }
}

fn rows_or_cells(value: usize) -> LengthPercentage {
    LengthPercentage::length(value.min(240) as f32)
}

fn alignment(align: Align) -> AlignItems {
    match align {
        Align::Stretch => AlignItems::STRETCH,
        Align::Start => AlignItems::FLEX_START,
        Align::Center => AlignItems::CENTER,
        Align::End => AlignItems::FLEX_END,
    }
}

fn distribution(justify: Justify) -> AlignContent {
    match justify {
        Justify::Start => AlignContent::FLEX_START,
        Justify::Center => AlignContent::CENTER,
        Justify::End => AlignContent::FLEX_END,
        Justify::Between => AlignContent::SPACE_BETWEEN,
        Justify::Around => AlignContent::SPACE_AROUND,
        Justify::Evenly => AlignContent::SPACE_EVENLY,
    }
}

fn track(source: &Track, calc: &mut Calc) -> Vec<GridTemplateComponent<String>> {
    let fixed = |calc: &mut Calc, length: Length| match length {
        // A terminal cannot be scrolled sideways: a stated width is as far as a track grows,
        // and it gives way when the others need the room.
        Length::Cells(n) => minmax(
            MinTrackSizingFunction::length(0.0),
            MaxTrackSizingFunction::length(n as f32),
        ),
        Length::Percent(p) => minmax(
            MinTrackSizingFunction::percent(p as f32 / 100.0),
            MaxTrackSizingFunction::percent(p as f32 / 100.0),
        ),
        Length::Mixed { percent, cells } => {
            let handle = calc.handle(percent, cells);
            minmax(
                MinTrackSizingFunction::calc(handle),
                MaxTrackSizingFunction::calc(handle),
            )
        }
    };
    let single = |size: TrackSizingFunction| vec![GridTemplateComponent::Single(size)];
    match source {
        Track::Fixed(length) => single(fixed(calc, *length)),
        Track::Fraction(share) => single(fr((*share).clamp(1, 1000) as f32)),
        Track::Share(share) => single(minmax(
            MinTrackSizingFunction::length(0.0),
            MaxTrackSizingFunction::fr((*share).clamp(1, 1000) as f32),
        )),
        Track::Content | Track::Fit => single(auto()),
        Track::Auto(minimum) => {
            let minimum = match minimum {
                Length::Cells(n) => MinTrackSizingFunction::length((*n).max(1) as f32),
                Length::Percent(p) => MinTrackSizingFunction::percent(*p as f32 / 100.0),
                Length::Mixed { percent, cells } => {
                    MinTrackSizingFunction::calc(calc.handle(*percent, *cells))
                }
            };
            vec![repeat(
                RepetitionCount::AutoFill,
                vec![minmax(minimum, MaxTrackSizingFunction::fr(1.0))],
            )]
        }
    }
}

/// Where an item starts and ends on one axis, from `grid-row` or `grid-column`.
fn placement(start: i32, end: i32, span_count: usize) -> Line<GridPlacement<String>> {
    let number = |n: i32| {
        if n == 0 {
            GridPlacement::Auto
        } else {
            line(n.clamp(-1000, 1000) as i16)
        }
    };
    if span_count == usize::MAX {
        return Line {
            start: line(1),
            end: line(-1),
        };
    }
    let spanned = || GridPlacement::Span(span_count.clamp(1, 1000) as u16);
    Line {
        start: number(start),
        end: if end != 0 {
            number(end)
        } else if span_count > 1 {
            spanned()
        } else {
            GridPlacement::Auto
        },
    }
}

/// The rows and columns a named area of `grid-template-areas` covers, as line numbers.
fn area(areas: &[Vec<String>], name: &str) -> Option<[i32; 4]> {
    let mut found: Option<[usize; 4]> = None;
    for (row, names) in areas.iter().enumerate().take(200) {
        for (column, cell) in names.iter().enumerate().take(64) {
            if cell == name {
                let bounds = found.get_or_insert([row, row, column, column]);
                bounds[0] = bounds[0].min(row);
                bounds[1] = bounds[1].max(row);
                bounds[2] = bounds[2].min(column);
                bounds[3] = bounds[3].max(column);
            }
        }
    }
    found.map(|[top, bottom, left, right]| {
        [
            top as i32 + 1,
            bottom as i32 + 2,
            left as i32 + 1,
            right as i32 + 2,
        ]
    })
}

/// The column an item placed by a name starts at, or ends at for `end`; zero when nothing in
/// the grid is called that.
fn named_column(areas: &[Vec<String>], lines: &[(String, i32)], name: &str, end: bool) -> i32 {
    let edge = if end { "-end" } else { "-start" };
    let line = |wanted: &str| {
        let found = lines.iter().find(|(name, _)| name == wanted);
        found.map(|(_, line)| *line)
    };
    // An area has a line on each side, called after it.
    let of_area = |name: &str, end: bool| area(areas, name).map(|at| at[if end { 3 } else { 2 }]);
    line(&format!("{name}{edge}"))
        .or_else(|| of_area(name, end))
        .or_else(|| line(name))
        .or_else(|| of_area(name.strip_suffix("-start")?, false))
        .or_else(|| of_area(name.strip_suffix("-end")?, true))
        .unwrap_or(0)
}

/// The style of the box an element makes. `areas` are the named areas of its parent grid, and
/// `lines` that grid's named lines.
pub(super) fn element(
    css: &Style,
    areas: &[Vec<String>],
    lines: &[(String, i32)],
    calc: &mut Calc,
) -> taffy::Style<String> {
    let mut style = taffy::Style::<String> {
        display: if css.grid {
            Display::Grid
        } else if css.flex || css.flex_column {
            Display::Flex
        } else if css.contains_floats {
            Display::FlowRoot
        } else {
            Display::Block
        },
        box_sizing: if css.border_box {
            BoxSizing::BorderBox
        } else {
            BoxSizing::ContentBox
        },
        ..Default::default()
    };
    let side = |value: usize, auto: bool| {
        if auto {
            LengthPercentageAuto::auto()
        } else {
            LengthPercentageAuto::length(value.min(240) as f32)
        }
    };
    style.margin = Rect {
        top: side(css.margin[0], false),
        right: side(css.margin[1], css.auto_margin_right),
        bottom: side(css.margin[2], false),
        left: side(css.margin[3], css.auto_margin_left),
    };
    // A negative margin over padding of its own gives a link a larger place to press
    // without moving what is in it. Rows are never drawn over, so take both away.
    style.padding = Rect {
        top: rows_or_cells(css.padding[0].saturating_sub(css.pulled[0])),
        right: rows_or_cells(css.padding[1]),
        bottom: rows_or_cells(css.padding[2].saturating_sub(css.pulled[1])),
        left: rows_or_cells(css.padding[3]),
    };
    let edge = |index: usize| rows_or_cells(css.borders[index].cells());
    style.border = Rect {
        top: edge(0),
        right: edge(1),
        bottom: edge(2),
        left: edge(3),
    };
    // A zero width on a box with content is a script that measured nothing: the words of a
    // browser overflow it, a terminal has to give them room.
    if let Some(width) = css
        .width
        .filter(|width| !matches!(width, Length::Cells(0) | Length::Percent(0)))
    {
        style.size.width = calc.dimension(width);
    }
    if let Some(width) = css.min_width {
        style.min_size.width = calc.limit(width);
    }
    if let Some(width) = css.max_width {
        style.max_size.width = calc.limit(width);
    } else if matches!(css.width, Some(Length::Cells(cells)) if cells > 8) {
        // A terminal cannot be scrolled sideways: nothing is wider than what holds it.
        style.max_size.width = LengthPercentageAuto::percent(1.0);
    }
    // A one line row sized in pixels is already that row in a terminal.
    let one_line = css.flex
        && css.align_items == Align::Center
        && css.background.is_none()
        && css.borders.iter().all(|side| side.cells() == 0);
    if let Some(height) = css.height.filter(|height| !(one_line && *height <= 3)) {
        style.min_size.height = LengthPercentageAuto::length(height.min(MAX_MIN_HEIGHT) as f32);
    }
    style.float = match css.float_side {
        1 => Float::Left,
        2 => Float::Right,
        _ => Float::None,
    };
    style.clear = match css.clear {
        1 => Clear::Left,
        2 => Clear::Right,
        3 => Clear::Both,
        _ => Clear::None,
    };
    let gap = Size {
        width: rows_or_cells(css.column_gap),
        height: rows_or_cells(css.row_gap),
    };
    if css.flex || css.flex_column {
        style.flex_direction = match (css.flex_column, css.column_reverse, css.reverse) {
            (true, true, _) => FlexDirection::ColumnReverse,
            (true, false, _) => FlexDirection::Column,
            (false, _, true) => FlexDirection::RowReverse,
            _ => FlexDirection::Row,
        };
        style.flex_wrap = if css.flex_wrap {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        };
        style.justify_content = distribution(css.justify);
        style.align_items = alignment(css.align_items);
        style.gap = gap;
    }
    if css.grid {
        // Items that fill column by column make their own; the single default one would take
        // all the room for the first.
        let implicit =
            css.grid_flow_column && matches!(css.columns.as_deref(), Some([Track::Fraction(1)]));
        let columns = match &css.named_columns {
            Some(named) => Some(&named.tracks),
            None => css.columns.as_ref(),
        };
        style.grid_template_columns = columns
            .into_iter()
            .flatten()
            .filter(|_| !implicit)
            .take(64)
            .flat_map(|source| track(source, calc))
            .collect();
        if css.grid_flow_column && css.grid_rows > 0 {
            style.grid_template_rows = (0..css.grid_rows.min(64))
                .map(|_| taffy::GridTemplateComponent::Single(taffy::prelude::auto()))
                .collect();
        }
        style.justify_content = distribution(css.justify);
        style.align_items = alignment(css.align_items);
        style.grid_auto_flow = match (css.grid_flow_column, css.grid_dense) {
            (true, true) => GridAutoFlow::ColumnDense,
            (true, false) => GridAutoFlow::Column,
            (false, true) => GridAutoFlow::RowDense,
            (false, false) => GridAutoFlow::Row,
        };
        style.gap = gap;
        if let Some(across) = css.justify_items {
            style.justify_items = alignment(across);
        }
    }
    // As an item of a flex or grid container; ignored elsewhere.
    style.flex_grow = css.flex_grow;
    style.flex_shrink = css.flex_shrink.unwrap_or(1.0);
    if let Some(basis) = css.flex_basis {
        style.flex_basis = calc.dimension(basis);
    }
    style.align_self = css.align_self.map(alignment);
    style.justify_self = css.justify_self.map(alignment);
    match css.grid_area.as_deref().and_then(|name| area(areas, name)) {
        Some([top, bottom, left, right]) => {
            style.grid_row = placement(top, bottom, 0);
            style.grid_column = placement(left, right, 0);
        }
        None => {
            style.grid_row = placement(css.grid_row_start, css.grid_row_end, css.grid_row_span);
            let names = match &css.grid_area {
                Some(area) => [Some(area.clone()), Some(area.clone())],
                None => css.grid_column_names.clone(),
            };
            let mut ends = [css.grid_start, css.grid_end];
            for (index, name) in names.iter().enumerate() {
                if let Some(name) = name {
                    ends[index] = named_column(areas, lines, name, index == 1);
                }
            }
            // One line names both sides: the item starts there.
            if ends[0] == ends[1] {
                ends[1] = 0;
            }
            style.grid_column = placement(ends[0], ends[1], css.grid_span);
        }
    }
    // Text never touches the float it flows around.
    // (Columns sized in percent are meant to fill the row.)
    let shared = matches!(css.width, Some(Length::Percent(_)));
    let touching = match style.float {
        Float::Left => Some(&mut style.margin.right),
        Float::Right => Some(&mut style.margin.left),
        Float::None => None,
    };
    if let Some(margin) = touching.filter(|m| !shared && **m == LengthPercentageAuto::length(0.0)) {
        *margin = LengthPercentageAuto::length(1.0);
    }
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_map_to_cells_and_calc_terms_resolve_against_the_parent() {
        let mut calc = Calc::default();
        let css = Style {
            width: Some(Length::Mixed {
                percent: 50,
                cells: -2,
            }),
            min_width: Some(Length::Cells(4)),
            max_width: Some(Length::Percent(80)),
            height: Some(400),
            margin: [1, 0, 1, 0],
            auto_margin_left: true,
            ..Style::default()
        };
        let style = element(&css, &[], &[], &mut calc);
        assert!(!style.size.width.is_auto());
        assert_eq!(style.min_size.width, LengthPercentageAuto::length(4.0));
        assert_eq!(style.max_size.width, LengthPercentageAuto::percent(0.8));
        assert_eq!(style.min_size.height, LengthPercentageAuto::length(8.0));
        assert!(style.margin.left.is_auto());
        assert_eq!(style.margin.top, LengthPercentageAuto::length(1.0));
        assert_eq!(calc.resolve(CalcHandle::from_bits(8), 40.0), 18.0);
        assert_eq!(calc.resolve(CalcHandle::from_bits(800), 40.0), 0.0);
        assert_eq!(calc.resolve(CalcHandle::from_bits(8), 2.0), 0.0);
    }

    #[test]
    fn a_named_area_becomes_its_rows_and_columns() {
        let areas: Vec<Vec<String>> = [["head", "head"], ["side", "main"], ["side", "foot"]]
            .iter()
            .map(|row| row.iter().map(|name| (*name).to_owned()).collect())
            .collect();
        assert_eq!(area(&areas, "head"), Some([1, 2, 1, 3]));
        assert_eq!(area(&areas, "side"), Some([2, 4, 1, 2]));
        assert_eq!(area(&areas, "none"), None);
    }
}
