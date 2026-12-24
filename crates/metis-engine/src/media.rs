//! Image decoding belongs to the isolated worker. Only bounded RGBA samples cross IPC.
use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{GenericImageView, ImageDecoder};
use serde::{Deserialize, Serialize};

pub const MAX_ENCODED: usize = 4 * 1024 * 1024;
/// Limits of one sample. In base64 the largest one stays well inside an IPC frame.
pub const MAX_WIDTH: u32 = 1600;
pub const MAX_HEIGHT: u32 = 1200;
pub const MAX_PIXELS: u32 = 1024 * 768;
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageRequest {
    pub data: String,
    /// The box to fit the picture into, in square pixels.
    pub width: u32,
    pub height: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub original_width: u32,
    pub original_height: u32,
    pub width: u32,
    pub height: u32,
    #[serde(with = "samples")]
    pub rgba: Vec<u8>,
}
/// Samples cross IPC as base64: a list of JSON numbers would take three times the space.
mod samples {
    use super::{Engine, STANDARD};
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(bytes))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
        let text = std::borrow::Cow::<str>::deserialize(from)?;
        STANDARD.decode(&*text).map_err(serde::de::Error::custom)
    }
}
fn sample_size(width: u32, height: u32) -> bool {
    (1..=MAX_WIDTH).contains(&width)
        && (1..=MAX_HEIGHT).contains(&height)
        && width * height <= MAX_PIXELS
}
/// A PNG file made from decoded samples, for terminals that take one.
pub fn png(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::ImageEncoder;
    if rgb.len() as u64 != u64::from(width) * u64::from(height) * 3 {
        bail!("Invalid sample size");
    }
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub).write_image(
        rgb,
        width,
        height,
        image::ExtendedColorType::Rgb8,
    )?;
    Ok(out)
}
impl Frame {
    pub fn validate(&self) -> Result<()> {
        if !(1..=4096).contains(&self.original_width)
            || !(1..=4096).contains(&self.original_height)
            || !sample_size(self.width, self.height)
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
    pub fn new(bytes: &[u8], width: u32, height: u32) -> Result<Self> {
        if bytes.len() > MAX_ENCODED {
            bail!("Image exceeds 4 MiB encoded limit");
        }
        Ok(Self {
            data: STANDARD.encode(bytes),
            width,
            height,
        })
    }
    pub fn validate(&self) -> Result<()> {
        if self.data.len() > MAX_ENCODED.div_ceil(3) * 4 || !sample_size(self.width, self.height) {
            bail!("Image request exceeds preview limits");
        }
        Ok(())
    }
}
/// Drawings are far larger once parsed than as text.
const MAX_SVG: usize = 512 * 1024;
fn is_svg(bytes: &[u8]) -> bool {
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]);
    let start = start.trim_start_matches('\u{feff}').trim_start();
    start.starts_with("<svg")
        || (start.starts_with("<?xml") || start.starts_with("<!")) && start.contains("<svg")
}
/// Shapes only: text needs fonts, which the sandbox does not have, and a drawing may load
/// nothing, neither files nor other pictures.
fn draw_svg(bytes: &[u8], width: u32, height: u32) -> Result<Frame> {
    use resvg::{tiny_skia, usvg};
    if bytes.len() > MAX_SVG {
        bail!("Drawing exceeds byte limit");
    }
    // The library's own resolvers would open files.
    let nothing = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let options = usvg::Options {
        max_depth: 64,
        ..Default::default()
    };
    let tree = usvg::Tree::from_data(bytes, &options, &nothing).context("Invalid drawing")?;
    let size = tree.size();
    let scale = (width as f32 / size.width()).min(height as f32 / size.height());
    let side = |length: f32, most: u32| ((length * scale).round() as u32).clamp(1, most);
    let (width, height) = (side(size.width(), width), side(size.height(), height));
    let mut canvas = tiny_skia::Pixmap::new(width, height).context("Invalid drawing size")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(
            width as f32 / size.width(),
            height as f32 / size.height(),
        ),
        &mut canvas.as_mut(),
    );
    let original = |length: f32| (length.round() as u32).clamp(1, 4096);
    let frame = Frame {
        original_width: original(size.width()),
        original_height: original(size.height()),
        width,
        height,
        rgba: canvas
            .pixels()
            .iter()
            .flat_map(|pixel| {
                let color = pixel.demultiply();
                [color.red(), color.green(), color.blue(), color.alpha()]
            })
            .collect(),
    };
    if frame
        .rgba
        .iter()
        .skip(3)
        .step_by(4)
        .all(|alpha| *alpha == 0)
    {
        bail!("Nothing to show in this drawing");
    }
    frame.validate()?;
    Ok(frame)
}
pub fn decode(request: ImageRequest) -> Result<Frame> {
    request.validate()?;
    let bytes = STANDARD
        .decode(request.data)
        .context("Invalid image encoding")?;
    if bytes.len() > MAX_ENCODED {
        bail!("Image exceeds byte limit");
    }
    if is_svg(&bytes) {
        return draw_svg(&bytes, request.width, request.height);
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
        request.width,
        request.height,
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
        assert!(decode(ImageRequest::new(&bmp, 40, 20).unwrap()).is_err());
        bmp[18..22].copy_from_slice(&8u32.to_le_bytes());
        bmp[22..26].copy_from_slice(&4u32.to_le_bytes());
        assert!(decode(ImageRequest::new(&bmp, 40, 20).unwrap()).is_err());
        assert!(ImageRequest::new(&vec![0; MAX_ENCODED + 1], 40, 20).is_err());
    }
    #[test]
    fn drawings_scale_to_their_box_and_load_nothing() {
        let draw = |svg: &str| decode(ImageRequest::new(svg.as_bytes(), 80, 80).unwrap());
        let logo = "<?xml version='1.0'?><svg xmlns='http://www.w3.org/2000/svg' width='20' height='10'><rect width='10' height='10' fill='#f00'/></svg>";
        let frame = draw(logo).unwrap();
        assert_eq!((frame.width, frame.height), (80, 40));
        assert_eq!((frame.original_width, frame.original_height), (20, 10));
        assert_eq!(frame.pixel(5, 5), [255, 0, 0, 255]);
        assert_eq!(frame.pixel(75, 5)[3], 0);
        for bad in [
            "<svg",
            "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'><text>words</text></svg>",
            "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'><image href='/etc/hostname' width='9' height='9'/></svg>",
            &format!("<svg xmlns='http://www.w3.org/2000/svg'>{}</svg>", " ".repeat(MAX_SVG)),
        ] {
            assert!(draw(bad).is_err(), "{}", &bad[..bad.len().min(90)]);
        }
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
            let frame = decode(ImageRequest::new(bytes.get_ref(), 40, 20).unwrap()).unwrap();
            assert_eq!((frame.width, frame.height), (40, 20));
            assert!((frame.pixel(0, 0)[0] as i32 - 240).abs() < 10);
        }
    }
    #[test]
    fn the_largest_sample_fits_an_ipc_frame() {
        let frame = Frame {
            original_width: 4096,
            original_height: 2929,
            width: 1024,
            height: 768,
            rgba: (0..MAX_PIXELS * 4).map(|n| n as u8).collect(),
        };
        frame.validate().unwrap();
        let text = serde_json::to_string(&frame).unwrap();
        assert!(text.len() < crate::engine::MAX_OUTPUT / 4 * 3);
        let back: Frame = serde_json::from_str(&text).unwrap();
        assert_eq!(back.rgba, frame.rgba);
        let damaged = text.replacen("\"rgba\":\"A", "\"rgba\":\"*", 1);
        assert!(serde_json::from_str::<Frame>(&damaged).is_err());
    }
    #[test]
    fn malformed_requests_and_frames_are_rejected() {
        assert!(decode(ImageRequest::new(b"not an image", 40, 20).unwrap()).is_err());
        let mut request = ImageRequest::new(b"test", 40, 20).unwrap();
        request.width = u32::MAX;
        assert!(request.validate().is_err());
        let frame = Frame {
            original_width: 1,
            original_height: 1,
            width: u32::MAX,
            height: 2,
            rgba: vec![],
        };
        assert!(frame.validate().is_err());
        // Each side is allowed, but not both together.
        let mut request = ImageRequest::new(b"test", MAX_WIDTH, MAX_HEIGHT).unwrap();
        assert!(request.validate().is_err());
        request.height = 100;
        assert!(request.validate().is_ok());
        assert!(png(2, 2, &[0; 11]).is_err());
    }
}
