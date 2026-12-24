//! Native terminal raster: two sampled pixels per text cell, or luminance ASCII.
use crate::terminal::Depth;
use metis_engine::media::Frame;
use ratatui::{buffer::Buffer, layout::Rect, style::Color, widgets::Widget};
pub struct Image<'a> {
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
            frame: &frame,
            depth: Depth::Mono,
            ascii: true,
            background: None,
        }
        .render(area, &mut buffer);
        assert_ne!(buffer[(0, 0)].symbol(), "▀");
        assert_eq!(buffer[(0, 0)].fg, Color::Reset);
    }
}
