//! Reproduce the tiny synthetic codec fixtures used by the PTY media tests.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("Provide an output directory")?,
    );
    std::fs::create_dir_all(&path)?;
    let pixels = image::RgbaImage::from_fn(16, 8, |x, y| {
        image::Rgba([
            if x < 8 { 255 } else { 0 },
            if y < 4 { 40 } else { 210 },
            if x < 8 { 0 } else { 255 },
            255,
        ])
    });
    let image = image::DynamicImage::ImageRgba8(pixels);
    for (format, extension) in [
        (image::ImageFormat::Png, "png"),
        (image::ImageFormat::Jpeg, "jpg"),
        (image::ImageFormat::Gif, "gif"),
        (image::ImageFormat::WebP, "webp"),
        (image::ImageFormat::Bmp, "bmp"),
        (image::ImageFormat::Ico, "ico"),
    ] {
        let mut output = std::io::Cursor::new(Vec::new());
        image.write_to(&mut output, format)?;
        std::fs::write(
            path.join(format!("fixture.{extension}")),
            output.into_inner(),
        )?;
    }
    Ok(())
}
