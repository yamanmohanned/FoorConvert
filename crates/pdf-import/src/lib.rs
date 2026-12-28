//! PDF inspection, rasterisation and native vector extraction (pure Rust,
//! `hayro`). Document scripts and actions are never executed.
//!
//! Extracted coordinates are pixels of the page rendered at the chosen DPI
//! (x right, y down), so vector and raster evidence share one frame.

mod extract;

pub use extract::{PaintedPath, TextRun, VectorPage};

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use image::RgbaImage;
use serde::Serialize;
use thiserror::Error;

pub const DEFAULT_DPI: f64 = 200.0;
const MAX_PAGES: usize = 2000;
const MAX_SIDE: f32 = 16_000.0;
const MAX_PIXELS: f64 = 80_000_000.0;

#[derive(Debug, Error)]
pub enum PdfError {
    #[error("the PDF could not be read: {0}")]
    Malformed(String),
    #[error("the PDF is password protected")]
    Encrypted,
    #[error("page {0} does not exist")]
    NoSuchPage(u32),
    #[error("the PDF has no pages")]
    Empty,
    #[error("the page is too large to render at this resolution")]
    TooLarge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PageKind {
    Vector,
    Raster,
    Mixed,
    Empty,
}

#[derive(Clone, Debug, Serialize)]
pub struct PageInfo {
    pub index: u32,
    pub width_pt: f64,
    pub height_pt: f64,
    pub paths: usize,
    pub images: usize,
    pub glyphs: usize,
    pub kind: PageKind,
}

fn open(bytes: &[u8]) -> Result<Pdf, PdfError> {
    let pdf = Pdf::new(bytes.to_vec()).map_err(|e| match e {
        LoadPdfError::Decryption(_) => PdfError::Encrypted,
        LoadPdfError::Invalid => PdfError::Malformed("invalid or unsupported structure".into()),
    })?;
    if pdf.pages().is_empty() {
        return Err(PdfError::Empty);
    }
    if pdf.pages().len() > MAX_PAGES {
        return Err(PdfError::Malformed(format!("more than {MAX_PAGES} pages")));
    }
    Ok(pdf)
}

fn scale_for(width_pt: f32, height_pt: f32, dpi: f64) -> Result<f32, PdfError> {
    let scale = (dpi.clamp(36.0, 1200.0) / 72.0) as f32;
    let (w, h) = (width_pt * scale, height_pt * scale);
    if !(w >= 1.0 && h >= 1.0 && w <= MAX_SIDE && h <= MAX_SIDE && f64::from(w) * f64::from(h) <= MAX_PIXELS) {
        return Err(PdfError::TooLarge);
    }
    Ok(scale)
}

/// Summarise every page without rasterising.
pub fn inspect(bytes: &[u8]) -> Result<Vec<PageInfo>, PdfError> {
    let pdf = open(bytes)?;
    pdf.pages()
        .iter()
        .enumerate()
        .map(|(i, page)| {
            let (w, h) = page.render_dimensions();
            let stats = extract::extract(&pdf, page, 1.0);
            // Image area relative to the page decides raster versus vector.
            let coverage = stats.image_area / (f64::from(w) * f64::from(h)).max(1.0);
            let vector = stats.paths.len() + stats.texts.len() > 4;
            let kind = match (coverage > 0.25, vector) {
                (true, true) => PageKind::Mixed,
                (true, false) => PageKind::Raster,
                (false, _) if stats.paths.is_empty() && stats.texts.is_empty() && stats.images == 0 => {
                    PageKind::Empty
                }
                (false, _) => PageKind::Vector,
            };
            Ok(PageInfo {
                index: i as u32,
                width_pt: f64::from(w),
                height_pt: f64::from(h),
                paths: stats.paths.len(),
                images: stats.images,
                glyphs: stats.glyphs,
                kind,
            })
        })
        .collect()
}

/// Rasterise one page onto white.
pub fn render_page(bytes: &[u8], index: u32, dpi: f64) -> Result<RgbaImage, PdfError> {
    let pdf = open(bytes)?;
    let page = pdf.pages().get(index as usize).ok_or(PdfError::NoSuchPage(index))?;
    let (w, h) = page.render_dimensions();
    let scale = scale_for(w, h, dpi)?;
    let pixmap = hayro::render(
        page,
        &hayro::RenderCache::new(),
        &InterpreterSettings::default(),
        &hayro::RenderSettings::default(),
        &hayro::PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
    );
    let (width, height) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
    // The page is opaque, so premultiplied equals straight alpha.
    let data = pixmap.data_as_u8_slice().to_vec();
    RgbaImage::from_raw(width, height, data).ok_or(PdfError::TooLarge)
}

/// Native paths and text of one page, in pixels at `dpi`.
pub fn extract_page(bytes: &[u8], index: u32, dpi: f64) -> Result<VectorPage, PdfError> {
    let pdf = open(bytes)?;
    let page = pdf.pages().get(index as usize).ok_or(PdfError::NoSuchPage(index))?;
    let (w, h) = page.render_dimensions();
    let scale = scale_for(w, h, dpi)?;
    Ok(extract::extract(&pdf, page, f64::from(scale)))
}
