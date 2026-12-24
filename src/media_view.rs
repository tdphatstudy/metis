//! Native terminal raster: two colours per text cell in one of a few shapes, or luminance ASCII.
use crate::terminal::Depth;
use metis_engine::media::Frame;
use ratatui::{buffer::Buffer, layout::Rect, style::Color, widgets::Widget};
/// How finely a cell is divided. A cell has two colours however small its parts are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Blocks {
    /// `▀`, which every font has.
    #[default]
    Half,
    /// Two by two: `▚` and the like.
    Quadrants,
    /// Two by three. Few fonts have them; some terminals draw them without a font.
    Sextants,
}
impl Blocks {
    /// The character that shows the parts whose bit is set, from the top left by rows.
    fn symbol(self, mask: usize) -> char {
        const QUADRANTS: [char; 16] = [
            ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
        ];
        match (self, mask) {
            (Self::Sextants, 21) => '▌',
            (Self::Sextants, 42) => '▐',
            (Self::Sextants, 1..=62) => {
                // Unicode leaves out the two halves it already had.
                let index = mask - 1 - usize::from(mask > 21) - usize::from(mask > 42);
                char::from_u32(0x1fb00 + index as u32).unwrap_or('▀')
            }
            (Self::Sextants, _) => '█',
            _ => QUADRANTS[mask & 15],
        }
    }
}
/// The shape and the two colours nearest to the parts of a cell. Half blocks stay where a finer
/// shape would only follow noise.
fn shape(parts: &[[u8; 3]], blocks: Blocks) -> (char, [u8; 3], [u8; 3]) {
    let sum = |mask: usize| {
        let mut sum = [0i64; 3];
        let mut count = 0;
        for (index, part) in parts.iter().enumerate() {
            if mask >> index & 1 == 1 {
                for (total, value) in sum.iter_mut().zip(part) {
                    *total += i64::from(*value);
                }
                count += 1;
            }
        }
        (sum, count)
    };
    let all = (1usize << parts.len()) - 1;
    let square = |(sum, count): ([i64; 3], i64)| {
        sum.iter().map(|value| value * value).sum::<i64>() / count.max(1)
    };
    // The more the squares of the two sums weigh, the less is lost of the parts.
    let kept = |mask: usize| square(sum(mask)) + square(sum(all & !mask));
    let lost = |mask: usize| {
        let whole: i64 = parts
            .iter()
            .flatten()
            .map(|value| i64::from(*value) * i64::from(*value))
            .sum();
        (whole - kept(mask)).max(0)
    };
    // Swapping the colours gives the other half of the shapes.
    let best = (1..all)
        .step_by(2)
        .max_by_key(|mask| kept(*mask))
        .unwrap_or(1);
    let mean = |mask: usize| {
        let (sum, count) = sum(mask);
        sum.map(|value| (value / count.max(1)) as u8)
    };
    let half = 3;
    if blocks == Blocks::Quadrants && lost(half) * 3 <= lost(best) * 4 + 600 {
        return ('▀', mean(half), mean(all & !half));
    }
    (blocks.symbol(best), mean(best), mean(all & !best))
}
pub struct Image<'a> {
    pub blocks: Blocks,
    pub frame: &'a Frame,
    pub depth: Depth,
    pub ascii: bool,
    /// What shows through, or a checkerboard where nothing is known.
    pub background: Option<[u8; 3]>,
}
pub fn blend(pixel: [u8; 4], x: u32, y: u32) -> [u8; 3] {
    let background = if (x / 4 + y / 4).is_multiple_of(2) {
        192u32
    } else {
        224
    };
    let alpha = u32::from(pixel[3]);
    [0, 1, 2].map(|i| ((u32::from(pixel[i]) * alpha + background * (255 - alpha)) / 255) as u8)
}
pub fn over(pixel: [u8; 4], background: [u8; 3]) -> [u8; 3] {
    let alpha = u32::from(pixel[3]);
    [0, 1, 2].map(|i| {
        ((u32::from(pixel[i]) * alpha + u32::from(background[i]) * (255 - alpha)) / 255) as u8
    })
}
/// The mean of a block of samples: a sharp picture may have many for one cell.
fn average(frame: &Frame, columns: (u32, u32), rows: (u32, u32)) -> [u8; 4] {
    let mut sum = [0u64; 4];
    let mut count = 0;
    for y in rows.0..rows.1.max(rows.0 + 1) {
        for x in columns.0..columns.1.max(columns.0 + 1) {
            let pixel = frame.pixel(x, y).map(u64::from);
            for channel in 0..3 {
                sum[channel] += pixel[channel] * pixel[3] / 255;
            }
            sum[3] += pixel[3];
            count += 1;
        }
    }
    let alpha = sum[3];
    let color = |sum: u64| (sum * 255).checked_div(alpha).unwrap_or(0).min(255) as u8;
    [
        color(sum[0]),
        color(sum[1]),
        color(sum[2]),
        (alpha / count) as u8,
    ]
}
impl Widget for Image<'_> {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        const RAMP: [&str; 11] = [" ", ".", ":", "-", "=", "+", "*", "#", "%", "@", "█"];
        if area.width == 0 || area.height == 0 {
            return;
        }
        let width = self.frame.width.min(u32::from(area.width));
        let pixels = (self.frame.height * width / self.frame.width)
            .max(1)
            .min(u32::from(area.height) * 2);
        let width = (self.frame.width * pixels / self.frame.height)
            .max(1)
            .min(u32::from(area.width));
        let height = pixels.div_ceil(2);
        let pixel = |x: u32, y: u32| {
            let y = y.min(pixels - 1);
            average(
                self.frame,
                (
                    x * self.frame.width / width,
                    (x + 1) * self.frame.width / width,
                ),
                (
                    y * self.frame.height / pixels,
                    (y + 1) * self.frame.height / pixels,
                ),
            )
        };
        let blend = |pixel, x, y| match self.background {
            Some(color) => over(pixel, color),
            None => blend(pixel, x, y),
        };
        let left = (u32::from(area.width).saturating_sub(width) / 2) as u16;
        let fine = !self.ascii && matches!(self.depth, Depth::Ansi256 | Depth::TrueColor);
        let parts = match self.blocks {
            _ if !fine => 0,
            Blocks::Half => 0,
            Blocks::Quadrants => 2,
            Blocks::Sextants => 3,
        };
        if parts > 0 {
            let (wide, high) = (self.frame.width, self.frame.height);
            for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
                let mut colors = [[0u8; 3]; 6];
                for part in 0..parts * 2 {
                    let (column, row) = (x * 2 + part % 2, y * parts + part / 2);
                    // Two rows of square pixels make a cell, whatever it is divided into.
                    let from = |row: u32| (row * 2 * high / (pixels * parts)).min(high - 1);
                    let sample = average(
                        self.frame,
                        (
                            column * wide / (width * 2),
                            (column + 1) * wide / (width * 2),
                        ),
                        (from(row), from(row + 1)),
                    );
                    colors[part as usize] = blend(sample, x, row * 2 / parts);
                }
                let (symbol, front, back) = shape(&colors[..parts as usize * 2], self.blocks);
                let cell = &mut buffer[(area.x + left + x as u16, area.y + y as u16)];
                cell.set_char(symbol);
                if let Some(color) = self.depth.color(Color::Rgb(front[0], front[1], front[2])) {
                    cell.set_fg(color);
                }
                if let Some(color) = self.depth.color(Color::Rgb(back[0], back[1], back[2])) {
                    cell.set_bg(color);
                }
            }
            return;
        }
        for y in 0..height {
            for x in 0..width {
                let top = blend(pixel(x, y * 2), x, y * 2);
                let bottom = blend(pixel(x, y * 2 + 1), x, y * 2 + 1);
                let cell = &mut buffer[(area.x + left + x as u16, area.y + y as u16)];
                if self.ascii || self.depth == Depth::Mono {
                    let average = |i| (u32::from(top[i]) + u32::from(bottom[i])) / 2;
                    let luminance = (54 * average(0) + 183 * average(1) + 19 * average(2)) / 256;
                    let index = (luminance * 10 / 255) as usize;
                    cell.set_symbol(if index == 10 && self.ascii {
                        "@"
                    } else {
                        RAMP[index]
                    })
                    .set_fg(Color::Reset)
                    .set_bg(Color::Reset);
                } else {
                    cell.set_symbol("▀");
                    if let Some(color) = self.depth.color(Color::Rgb(top[0], top[1], top[2])) {
                        cell.set_fg(color);
                    }
                    if let Some(color) = self
                        .depth
                        .color(Color::Rgb(bottom[0], bottom[1], bottom[2]))
                    {
                        cell.set_bg(color);
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smaller_viewports_scale_the_whole_sample_instead_of_cropping() {
        let frame = Frame {
            original_width: 8,
            original_height: 8,
            width: 8,
            height: 8,
            rgba: vec![255; 8 * 8 * 4],
        };
        let area = Rect::new(0, 0, 2, 4);
        let mut buffer = Buffer::empty(area);
        Image {
            blocks: Blocks::Half,
            frame: &frame,
            depth: Depth::TrueColor,
            ascii: false,
            background: None,
        }
        .render(area, &mut buffer);
        assert_eq!(buffer[(0, 0)].symbol(), "▀");
        assert_eq!(buffer[(0, 1)].symbol(), " ");
    }
    #[test]
    fn colored_cells_and_ascii_use_the_same_pixels() {
        let frame = Frame {
            original_width: 1,
            original_height: 2,
            width: 1,
            height: 2,
            rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
        };
        let area = Rect::new(0, 0, 1, 1);
        let mut buffer = Buffer::empty(area);
        Image {
            blocks: Blocks::Half,
            frame: &frame,
            depth: Depth::TrueColor,
            ascii: false,
            background: None,
        }
        .render(area, &mut buffer);
        assert_eq!(buffer[(0, 0)].symbol(), "▀");
        assert_eq!(buffer[(0, 0)].fg, Color::Rgb(255, 0, 0));
        assert_eq!(buffer[(0, 0)].bg, Color::Rgb(0, 0, 255));
        Image {
            blocks: Blocks::Half,
            frame: &frame,
            depth: Depth::Mono,
            ascii: true,
            background: None,
        }
        .render(area, &mut buffer);
        assert_ne!(buffer[(0, 0)].symbol(), "▀");
        assert_eq!(buffer[(0, 0)].fg, Color::Reset);
    }
    fn drawn(rgb: &[[u8; 3]], width: u32, blocks: Blocks, depth: Depth) -> Buffer {
        let height = rgb.len() as u32 / width;
        let frame = Frame {
            original_width: width,
            original_height: height,
            width,
            height,
            rgba: rgb.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect(),
        };
        let area = Rect::new(0, 0, (width / 2) as u16, (height / 4) as u16);
        let mut buffer = Buffer::empty(area);
        Image {
            blocks,
            frame: &frame,
            depth,
            ascii: false,
            background: None,
        }
        .render(area, &mut buffer);
        buffer
    }
    #[test]
    fn finer_blocks_follow_the_edges_inside_a_cell() {
        const R: [u8; 3] = [255, 0, 0];
        const B: [u8; 3] = [0, 0, 255];
        // One cell of 2 by 4 square pixels: red at the left, and a red corner.
        let left = [R, B, R, B, R, B, R, B];
        let corner = [R, B, R, B, B, B, B, B];
        for (rgb, symbol) in [(left, "▌"), (corner, "▘")] {
            let buffer = drawn(&rgb, 2, Blocks::Quadrants, Depth::TrueColor);
            assert_eq!(buffer[(0, 0)].symbol(), symbol);
            assert_eq!(buffer[(0, 0)].fg, Color::Rgb(255, 0, 0));
            assert_eq!(buffer[(0, 0)].bg, Color::Rgb(0, 0, 255));
        }
        assert_eq!(
            drawn(&left, 2, Blocks::Sextants, Depth::TrueColor)[(0, 0)].symbol(),
            "▌"
        );
        // Nearly even cells and the sixteen colours of a console keep half blocks.
        let even: Vec<_> = (0..8u8).map(|n| [100 + n, 100, 100]).collect();
        for (rgb, depth) in [(&even[..], Depth::TrueColor), (&left[..], Depth::Ansi16)] {
            let buffer = drawn(rgb, 2, Blocks::Quadrants, depth);
            assert_eq!(buffer[(0, 0)].symbol(), "▀");
        }
        // The part of a sample that does not fill its last row of cells.
        let odd = drawn(&[R; 6 * 7], 6, Blocks::Sextants, Depth::TrueColor);
        assert!(odd
            .content()
            .iter()
            .all(|cell| cell.fg == Color::Rgb(255, 0, 0) || cell.symbol() == " "));
    }
    #[test]
    fn every_shape_has_its_own_character() {
        for (blocks, parts) in [(Blocks::Quadrants, 4), (Blocks::Sextants, 6)] {
            let all: std::collections::HashSet<char> = (1..1usize << parts)
                .map(|mask| blocks.symbol(mask))
                .collect();
            assert_eq!(all.len(), (1 << parts) - 1);
        }
        assert_eq!(Blocks::Sextants.symbol(1), '\u{1fb00}');
        assert_eq!(Blocks::Sextants.symbol(62), '\u{1fb3b}');
    }
}
