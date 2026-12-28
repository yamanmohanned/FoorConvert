//! Imported originals. The bytes are kept unmodified for the life of a project.

use document_model::SourceFormat;
use image_processing::{ImportLimits, LoadedImage, load_image, sniff_format};
use pdf_import::PageInfo;
use sha2::{Digest, Sha256};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SourceError {
    #[error(transparent)]
    Image(#[from] image_processing::ImageError),
    #[error(transparent)]
    Pdf(#[from] pdf_import::PdfError),
    #[error("the file is {0} MB; the limit is {1} MB")]
    FileTooLarge(u64, u64),
}

#[derive(Clone)]
pub struct SourceAsset {
    pub file_name: String,
    pub format: SourceFormat,
    pub bytes: std::sync::Arc<Vec<u8>>,
    pub sha256: String,
    /// PDF pages; empty for raster files.
    pub pages: Vec<PageInfo>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Keep only the final path component, without control characters.
pub fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = base.chars().filter(|c| !c.is_control()).take(180).collect();
    if clean.trim_matches('.').is_empty() { "source".into() } else { clean }
}

impl SourceAsset {
    /// Validate a file by content. The extension is never trusted.
    pub fn new(file_name: &str, bytes: Vec<u8>) -> Result<Self, SourceError> {
        let limits = ImportLimits::default();
        if bytes.len() as u64 > limits.max_file_bytes {
            return Err(SourceError::FileTooLarge(bytes.len() as u64 >> 20, limits.max_file_bytes >> 20));
        }
        let format = sniff_format(&bytes).ok_or(image_processing::ImageError::Unsupported)?;
        let pages = if format == SourceFormat::Pdf { pdf_import::inspect(&bytes)? } else { Vec::new() };
        Ok(Self {
            file_name: safe_file_name(file_name),
            format,
            sha256: sha256_hex(&bytes),
            pages,
            bytes: std::sync::Arc::new(bytes),
        })
    }

    /// The raster of the whole image, or of one PDF page at `dpi`.
    pub fn raster(&self, page: u32, dpi: f64) -> Result<LoadedImage, SourceError> {
        if self.format == SourceFormat::Pdf {
            let rgba = pdf_import::render_page(&self.bytes, page, dpi)?;
            Ok(LoadedImage { format: SourceFormat::Pdf, color: rgba })
        } else {
            Ok(load_image(&self.bytes, &ImportLimits::default())?)
        }
    }
}
