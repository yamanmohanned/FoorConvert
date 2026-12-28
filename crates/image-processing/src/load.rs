use std::io::Cursor;

use document_model::SourceFormat;
use image::{DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ImageError {
    #[error("unsupported file type: expected PNG, JPEG, TIFF, BMP or PDF")]
    Unsupported,
    #[error("the file is not a valid image: {0}")]
    Malformed(String),
    #[error("image is {width}×{height} pixels; the limit is {max_side} per side and {max_pixels} pixels in total")]
    TooLarge { width: u32, height: u32, max_side: u32, max_pixels: u64 },
    #[error("image is too small to contain a drawing ({0}×{1})")]
    TooSmall(u32, u32),
    #[error("could not encode image: {0}")]
    Encode(String),
}

#[derive(Clone, Copy, Debug)]
pub struct ImportLimits {
    pub max_side: u32,
    pub max_pixels: u64,
    pub max_file_bytes: u64,
}

impl Default for ImportLimits {
    fn default() -> Self {
        Self { max_side: 16_384, max_pixels: 80_000_000, max_file_bytes: 256 * 1024 * 1024 }
    }
}

/// A decoded source image. Transparency is composited onto white.
#[derive(Clone)]
pub struct LoadedImage {
    pub format: SourceFormat,
    pub color: RgbaImage,
}

impl LoadedImage {
    pub fn from_dynamic(format: SourceFormat, image: DynamicImage) -> Self {
        let mut color = image.into_rgba8();
        for p in color.pixels_mut() {
            let a = u32::from(p.0[3]);
            if a != 255 {
                for c in 0..3 {
                    p.0[c] = ((u32::from(p.0[c]) * a + 255 * (255 - a)) / 255) as u8;
                }
                p.0[3] = 255;
            }
        }
        Self { format, color }
    }

    pub fn gray(&self) -> GrayImage {
        let data = self
            .color
            .pixels()
            .map(|p| {
                ((u32::from(p.0[0]) * 299 + u32::from(p.0[1]) * 587 + u32::from(p.0[2]) * 114 + 500) / 1000) as u8
            })
            .collect();
        GrayImage::from_raw(self.color.width(), self.color.height(), data).expect("one byte per pixel")
    }
}

/// Identify a supported format from its magic bytes (never from the file name).
pub fn sniff_format(bytes: &[u8]) -> Option<SourceFormat> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(SourceFormat::Png)
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(SourceFormat::Jpeg)
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        Some(SourceFormat::Tiff)
    } else if bytes.starts_with(b"BM") {
        Some(SourceFormat::Bmp)
    } else if bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        Some(SourceFormat::Pdf)
    } else {
        None
    }
}

fn check_size(width: u32, height: u32, limits: &ImportLimits) -> Result<(), ImageError> {
    if width > limits.max_side || height > limits.max_side || u64::from(width) * u64::from(height) > limits.max_pixels
    {
        return Err(ImageError::TooLarge { width, height, max_side: limits.max_side, max_pixels: limits.max_pixels });
    }
    if width < 16 || height < 16 {
        return Err(ImageError::TooSmall(width, height));
    }
    Ok(())
}

/// Decode a raster file within `limits`, honouring EXIF orientation.
pub fn load_image(bytes: &[u8], limits: &ImportLimits) -> Result<LoadedImage, ImageError> {
    let format = sniff_format(bytes).ok_or(ImageError::Unsupported)?;
    let image_format = match format {
        SourceFormat::Png => ImageFormat::Png,
        SourceFormat::Jpeg => ImageFormat::Jpeg,
        SourceFormat::Tiff => ImageFormat::Tiff,
        SourceFormat::Bmp => ImageFormat::Bmp,
        SourceFormat::Pdf => return Err(ImageError::Unsupported),
    };
    let malformed = |e: image::ImageError| ImageError::Malformed(e.to_string());

    let mut reader = ImageReader::with_format(Cursor::new(bytes), image_format);
    let mut decode_limits = image::Limits::default();
    decode_limits.max_image_width = Some(limits.max_side);
    decode_limits.max_image_height = Some(limits.max_side);
    decode_limits.max_alloc = Some(limits.max_pixels * 16);
    reader.limits(decode_limits);

    // Read the header first so that oversized images are refused before decoding.
    let (w, h) = ImageReader::with_format(Cursor::new(bytes), image_format).into_dimensions().map_err(malformed)?;
    check_size(w, h, limits)?;

    let mut decoder = reader.into_decoder().map_err(malformed)?;
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).map_err(malformed)?;
    if let Some(o) = orientation {
        image.apply_orientation(o);
    }
    Ok(LoadedImage::from_dynamic(format, image))
}

pub fn encode_png_gray(image: &GrayImage) -> Result<Vec<u8>, ImageError> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).map_err(|e| ImageError::Encode(e.to_string()))?;
    Ok(out.into_inner())
}

pub fn encode_png_rgba(image: &RgbaImage) -> Result<Vec<u8>, ImageError> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).map_err(|e| ImageError::Encode(e.to_string()))?;
    Ok(out.into_inner())
}
