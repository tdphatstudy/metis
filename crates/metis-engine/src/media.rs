//! Image decoding belongs to the isolated worker. Only bounded RGBA samples cross IPC.
use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{GenericImageView, ImageDecoder};
use serde::{Deserialize, Serialize};

pub const MAX_ENCODED: usize = 4 * 1024 * 1024;
pub const MAX_COLUMNS: u32 = 240;
pub const MAX_PIXEL_ROWS: u32 = 160;
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageRequest {
    pub data: String,
    pub columns: u32,
    pub rows: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub original_width: u32,
    pub original_height: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
impl Frame {
    pub fn validate(&self) -> Result<()> {
        if !(1..=4096).contains(&self.original_width)
            || !(1..=4096).contains(&self.original_height)
            || !(1..=MAX_COLUMNS).contains(&self.width)
            || !(1..=MAX_PIXEL_ROWS).contains(&self.height)
            || self.rgba.len() != self.width as usize * self.height as usize * 4
        {
            bail!("Invalid preview frame");
        }
        Ok(())
    }
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let offset = ((y.min(self.height - 1) * self.width + x.min(self.width - 1)) * 4) as usize;
        self.rgba[offset..offset + 4]
            .try_into()
            .expect("validated RGBA pixel")
    }
}
impl ImageRequest {
    pub fn new(bytes: &[u8], columns: u32, rows: u32) -> Result<Self> {
        if bytes.len() > MAX_ENCODED {
            bail!("Image exceeds 4 MiB encoded limit");
        }
        Ok(Self {
            data: STANDARD.encode(bytes),
            columns: columns.clamp(1, MAX_COLUMNS),
            rows: rows.clamp(1, MAX_PIXEL_ROWS / 2),
        })
    }
    pub fn validate(&self) -> Result<()> {
        if self.data.len() > MAX_ENCODED.div_ceil(3) * 4
            || !(1..=MAX_COLUMNS).contains(&self.columns)
            || !(1..=MAX_PIXEL_ROWS / 2).contains(&self.rows)
        {
            bail!("Image request exceeds preview limits");
        }
        Ok(())
    }
}
pub fn decode(request: ImageRequest) -> Result<Frame> {
    request.validate()?;
    let bytes = STANDARD
        .decode(request.data)
        .context("Invalid image encoding")?;
    if bytes.len() > MAX_ENCODED {
        bail!("Image exceeds byte limit");
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let decoder = reader.into_decoder()?;
    let (original_width, original_height) = decoder.dimensions();
    if original_width == 0
        || original_height == 0
        || u64::from(original_width) * u64::from(original_height) > 12_000_000
        || decoder.total_bytes() > 48 * 1024 * 1024
    {
        bail!("Decoded image exceeds preview limits");
    }
    let image = image::DynamicImage::from_decoder(decoder)?;
    let scaled = image.resize(
        request.columns,
        request.rows * 2,
        image::imageops::FilterType::Triangle,
    );
    let (width, height) = scaled.dimensions();
    let frame = Frame {
        original_width,
        original_height,
        width,
        height,
        rgba: scaled.to_rgba8().into_raw(),
    };
    frame.validate()?;
    Ok(frame)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oversized_headers_and_truncated_pixels_fail_before_rendering() {
        // BMP header declares a 5000 x 5000 24-bit bitmap, without pixel data.
        let mut bmp = vec![0u8; 54];
        bmp[..2].copy_from_slice(b"BM");
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&5000u32.to_le_bytes());
        bmp[22..26].copy_from_slice(&5000u32.to_le_bytes());
        bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
        assert!(decode(ImageRequest::new(&bmp, 40, 10).unwrap()).is_err());
        bmp[18..22].copy_from_slice(&8u32.to_le_bytes());
        bmp[22..26].copy_from_slice(&4u32.to_le_bytes());
        assert!(decode(ImageRequest::new(&bmp, 40, 10).unwrap()).is_err());
        assert!(ImageRequest::new(&vec![0; MAX_ENCODED + 1], 40, 10).is_err());
    }
    #[test]
    fn decoding_preserves_aspect_and_rgba_without_files() {
        for format in [
            image::ImageFormat::Png,
            image::ImageFormat::Jpeg,
            image::ImageFormat::Gif,
            image::ImageFormat::WebP,
            image::ImageFormat::Bmp,
            image::ImageFormat::Ico,
        ] {
            let image = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
                8,
                4,
                image::Rgba([240, 30, 20, 255]),
            ));
            let mut bytes = std::io::Cursor::new(Vec::new());
            image.write_to(&mut bytes, format).unwrap();
            let frame = decode(ImageRequest::new(bytes.get_ref(), 40, 10).unwrap()).unwrap();
            assert_eq!((frame.width, frame.height), (40, 20));
            assert!((frame.pixel(0, 0)[0] as i32 - 240).abs() < 10);
        }
    }
    #[test]
    fn malformed_requests_and_frames_are_rejected() {
        assert!(decode(ImageRequest::new(b"not an image", 40, 10).unwrap()).is_err());
        let mut request = ImageRequest::new(b"test", 40, 10).unwrap();
        request.columns = u32::MAX;
        assert!(request.validate().is_err());
        let frame = Frame {
            original_width: 1,
            original_height: 1,
            width: u32::MAX,
            height: 2,
            rgba: vec![],
        };
        assert!(frame.validate().is_err());
    }
}
