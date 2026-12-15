//! Paint bounded document rectangles under text, with viewport clipping.
use metis_engine::engine::Background;
use metis_engine::{css::BorderStyle, engine::Border};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};
pub struct Backgrounds<'a> {
    pub paints: &'a [Background],
    pub scroll: usize,
    pub horizontal: usize,
    pub depth: crate::terminal::Depth,
}
impl Widget for Backgrounds<'_> {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        for paint in self.paints {
            let x = paint.column.max(self.horizontal);
            let end_x = paint
                .column
                .saturating_add(paint.width)
                .min(self.horizontal.saturating_add(area.width as usize));
            let y = paint.line.max(self.scroll);
            let end_y = paint
                .line
                .saturating_add(paint.height)
                .min(self.scroll.saturating_add(area.height as usize));
            if end_x <= x || end_y <= y {
                continue;
            }
            let Some((r, g, b)) = metis_engine::colors::rgb(&paint.color) else {
                continue;
            };
            let Some(color) = self.depth.color(Color::Rgb(r, g, b)) else {
                continue;
            };
            let rect = Rect::new(
                area.x + (x - self.horizontal) as u16,
                area.y + (y - self.scroll) as u16,
                (end_x - x) as u16,
                (end_y - y) as u16,
            );
            buffer.set_style(rect, Style::default().bg(color));
        }
    }
}
/// Borders paint after foreground text. The worker reserves these cells outside
/// content/padding; the widget never parses page CSS or chooses box geometry.
pub struct Borders<'a> {
    pub paints: &'a [Border],
    pub scroll: usize,
    pub horizontal: usize,
    pub depth: crate::terminal::Depth,
    pub ascii: bool,
}
fn border_symbol(
    style: BorderStyle,
    coordinate: usize,
    horizontal: bool,
    ascii: bool,
) -> Option<&'static str> {
    match style {
        BorderStyle::None | BorderStyle::Hidden => None,
        BorderStyle::Dotted if !coordinate.is_multiple_of(2) => None,
        BorderStyle::Dashed if coordinate % 4 >= 2 => None,
        BorderStyle::Dotted => Some(if ascii { "." } else { "·" }),
        BorderStyle::Double => Some(if horizontal {
            if ascii {
                "="
            } else {
                "═"
            }
        } else if ascii {
            ":"
        } else {
            "║"
        }),
        _ => Some(if horizontal {
            if ascii {
                "-"
            } else {
                "─"
            }
        } else if ascii {
            "|"
        } else {
            "│"
        }),
    }
}
impl Borders<'_> {
    fn paint(&self, border: &Border, x: usize, y: usize) -> Option<(usize, &'static str)> {
        let sides = &border.sides;
        let horizontal = if y < sides[0].cells() {
            Some(0)
        } else if y >= border.height.saturating_sub(sides[2].cells()) {
            Some(2)
        } else {
            None
        };
        let side = horizontal.or_else(|| {
            if x < sides[3].cells() {
                Some(3)
            } else if x >= border.width.saturating_sub(sides[1].cells()) {
                Some(1)
            } else {
                None
            }
        })?;
        if sides[side].color.as_deref() == Some("transparent") {
            return None;
        }
        let ascii = self.ascii || self.depth == crate::terminal::Depth::Mono;
        if let Some(top_bottom) = horizontal {
            let corner_side = if x == 0 {
                Some(3)
            } else if x == border.width - 1 {
                Some(1)
            } else {
                None
            };
            if (y == 0 || y == border.height - 1)
                && corner_side.is_some_and(|s| {
                    sides[s].cells() > 0 && sides[s].color.as_deref() != Some("transparent")
                })
            {
                let right = x > 0;
                let bottom = top_bottom == 2;
                let double = sides[top_bottom].style == BorderStyle::Double
                    && sides[corner_side.unwrap()].style == BorderStyle::Double;
                let symbol = if ascii {
                    "+"
                } else {
                    match (double, bottom, right) {
                        (true, false, false) => "╔",
                        (true, false, true) => "╗",
                        (true, true, false) => "╚",
                        (true, true, true) => "╝",
                        (false, false, false) => "┌",
                        (false, false, true) => "┐",
                        (false, true, false) => "└",
                        (false, true, true) => "┘",
                    }
                };
                return Some((side, symbol));
            }
        }
        let coordinate = if horizontal.is_some() { x } else { y };
        border_symbol(sides[side].style, coordinate, horizontal.is_some(), ascii)
            .map(|symbol| (side, symbol))
    }
}
impl Widget for Borders<'_> {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        for border in self.paints {
            if border.width == 0 || border.height == 0 {
                continue;
            }
            let x = border.column.max(self.horizontal);
            let end_x = border
                .column
                .saturating_add(border.width)
                .min(self.horizontal.saturating_add(area.width as usize));
            let y = border.line.max(self.scroll);
            let end_y = border
                .line
                .saturating_add(border.height)
                .min(self.scroll.saturating_add(area.height as usize));
            let colors: [Option<Color>; 4] = std::array::from_fn(|side| {
                border.sides[side]
                    .color
                    .as_deref()
                    .and_then(metis_engine::colors::rgb)
                    .and_then(|(r, g, b)| self.depth.color(Color::Rgb(r, g, b)))
            });
            let mut draw = |column, row| {
                let Some((side, symbol)) =
                    self.paint(border, column - border.column, row - border.line)
                else {
                    return;
                };
                let point = (
                    area.x + (column - self.horizontal) as u16,
                    area.y + (row - self.scroll) as u16,
                );
                // Preformatted content can overflow its declared box. Keep its
                // visible graphemes (including wide-character continuation cells)
                // instead of letting an overlaid border destroy code/text.
                if !matches!(buffer[point].symbol(), " " | "")
                    || (point.0 > area.x
                        && unicode_width::UnicodeWidthStr::width(
                            buffer[(point.0 - 1, point.1)].symbol(),
                        ) > 1)
                {
                    return;
                }
                let cell = &mut buffer[point];
                cell.set_symbol(symbol);
                if let Some(color) = colors[side] {
                    cell.set_style(Style::default().fg(color));
                }
            };
            for row in y..end_y {
                let local = row - border.line;
                if local < border.sides[0].cells()
                    || local >= border.height.saturating_sub(border.sides[2].cells())
                {
                    for column in x..end_x {
                        draw(column, row);
                    }
                } else {
                    let left_end = border
                        .column
                        .saturating_add(border.sides[3].cells())
                        .min(end_x);
                    for column in x..left_end {
                        draw(column, row);
                    }
                    let right_start = border
                        .column
                        .saturating_add(border.width.saturating_sub(border.sides[1].cells()))
                        .max(x)
                        .max(left_end);
                    for column in right_start..end_x {
                        draw(column, row);
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Depth;
    use metis_engine::css::BorderSide;
    fn border(style: BorderStyle) -> Border {
        Border {
            line: 0,
            column: 0,
            width: 8,
            height: 5,
            sides: std::array::from_fn(|_| BorderSide {
                width: 1,
                style,
                color: Some("red".into()),
            }),
        }
    }
    #[test]
    fn borders_clip_both_axes_keep_content_backgrounds_and_quantize_colors() {
        let paints = [border(BorderStyle::Solid)];
        let area = Rect::new(4, 7, 5, 3);
        let mut buffer = Buffer::empty(area);
        buffer.set_style(area, Style::default().bg(Color::Blue));
        buffer[(4, 7)].set_symbol("字");
        Borders {
            paints: &paints,
            scroll: 2,
            horizontal: 3,
            depth: Depth::TrueColor,
            ascii: false,
        }
        .render(area, &mut buffer);
        assert_eq!(buffer[(4, 7)].symbol(), "字", "content cell is untouched");
        assert_eq!(buffer[(8, 7)].symbol(), "│");
        assert_eq!(buffer[(4, 9)].symbol(), "─");
        assert_eq!(buffer[(8, 9)].symbol(), "┘");
        assert_eq!(buffer[(8, 9)].fg, Color::Rgb(255, 0, 0));
        assert_eq!(buffer[(8, 9)].bg, Color::Blue);
        let full = Rect::new(0, 0, 8, 5);
        let mut buffer = Buffer::empty(full);
        Borders {
            paints: &paints,
            scroll: 0,
            horizontal: 0,
            depth: Depth::Ansi256,
            ascii: true,
        }
        .render(full, &mut buffer);
        assert_eq!(buffer[(0, 0)].symbol(), "+");
        assert_eq!(buffer[(1, 0)].symbol(), "-");
        assert_eq!(buffer[(0, 1)].symbol(), "|");
        assert_eq!(
            buffer[(1, 0)].fg,
            Depth::Ansi256.color(Color::Rgb(255, 0, 0)).unwrap()
        );
        let mut buffer = Buffer::empty(full);
        Borders {
            paints: &paints,
            scroll: 0,
            horizontal: 0,
            depth: Depth::Mono,
            ascii: false,
        }
        .render(full, &mut buffer);
        assert_eq!(buffer[(0, 0)].symbol(), "+");
        assert_eq!(buffer[(0, 0)].fg, Color::Reset);
    }
    #[test]
    fn border_patterns_transparency_and_extreme_offscreen_geometry_are_safe() {
        let full = Rect::new(0, 0, 8, 5);
        for (pattern, expected) in [
            (BorderStyle::Dotted, "·"),
            (BorderStyle::Dashed, "─"),
            (BorderStyle::Double, "═"),
        ] {
            let paints = [border(pattern)];
            let mut buffer = Buffer::empty(full);
            Borders {
                paints: &paints,
                scroll: 0,
                horizontal: 0,
                depth: Depth::TrueColor,
                ascii: false,
            }
            .render(full, &mut buffer);
            assert_eq!(buffer[(4, 0)].symbol(), expected);
            if pattern == BorderStyle::Dotted {
                assert_eq!(buffer[(3, 0)].symbol(), " ");
            }
            if pattern == BorderStyle::Dashed {
                assert_eq!(buffer[(3, 0)].symbol(), " ");
            }
        }
        let mut paint = border(BorderStyle::Solid);
        paint.sides[0].color = Some("transparent".into());
        let mut buffer = Buffer::empty(full);
        buffer[(1, 0)].set_symbol("x");
        Borders {
            paints: &[paint],
            scroll: 0,
            horizontal: 0,
            depth: Depth::TrueColor,
            ascii: false,
        }
        .render(full, &mut buffer);
        assert_eq!(buffer[(1, 0)].symbol(), "x");
        assert_eq!(buffer[(0, 2)].symbol(), "│");
        let mut inherited = border(BorderStyle::Solid);
        for side in &mut inherited.sides {
            side.color = None;
        }
        let mut light = Buffer::empty(full);
        light.set_style(full, Style::default().fg(Color::Black).bg(Color::White));
        light[(6, 2)].set_symbol("日");
        light[(7, 2)].set_symbol(" ");
        light[(0, 3)].set_symbol("x");
        Borders {
            paints: &[inherited],
            scroll: 0,
            horizontal: 0,
            depth: Depth::TrueColor,
            ascii: false,
        }
        .render(full, &mut light);
        assert_eq!(light[(0, 0)].fg, Color::Black);
        assert_eq!(light[(0, 0)].bg, Color::White);
        assert_eq!(
            light[(7, 2)].symbol(),
            " ",
            "wide continuation must survive"
        );
        assert_eq!(light[(0, 3)].symbol(), "x", "overflow content must survive");
        let mut hostile = border(BorderStyle::Solid);
        hostile.line = usize::MAX;
        hostile.column = usize::MAX;
        Borders {
            paints: &[hostile],
            scroll: 0,
            horizontal: 0,
            depth: Depth::TrueColor,
            ascii: false,
        }
        .render(full, &mut buffer);
    }
    #[test]
    fn layers_clip_and_preserve_text_in_both_scroll_directions() {
        let paints = vec![
            Background {
                line: 0,
                column: 0,
                width: 8,
                height: 6,
                color: "red".into(),
            },
            Background {
                line: 2,
                column: 3,
                width: 3,
                height: 2,
                color: "blue".into(),
            },
        ];
        let area = Rect::new(5, 2, 4, 3);
        let mut buffer = Buffer::empty(area);
        buffer[(5, 2)].set_symbol("A");
        Backgrounds {
            paints: &paints,
            scroll: 2,
            horizontal: 2,
            depth: Depth::TrueColor,
        }
        .render(area, &mut buffer);
        assert_eq!(buffer[(5, 2)].symbol(), "A");
        assert_eq!(buffer[(5, 2)].bg, Color::Rgb(255, 0, 0));
        assert_eq!(buffer[(6, 2)].bg, Color::Rgb(0, 0, 255));
        assert_eq!(buffer[(8, 3)].bg, Color::Rgb(0, 0, 255));
        assert_eq!(buffer[(6, 4)].bg, Color::Rgb(255, 0, 0));
        let mut buffer = Buffer::empty(area);
        Backgrounds {
            paints: &paints,
            scroll: 0,
            horizontal: 0,
            depth: Depth::Mono,
        }
        .render(area, &mut buffer);
        assert_eq!(buffer[(5, 2)].bg, Color::Reset);
    }
}
