//! Paint bounded document rectangles under text, with viewport clipping.
use metis_engine::engine::Background;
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
#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Depth;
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
