//! Export of a document to DXF, SVG, PDF, PNG, JSON and CSV.
//!
//! All graphical formats are written from one intermediate [`Drawing`], so
//! they cannot disagree with each other or with the on-screen view.

mod drawing;
mod dxf;
mod pdf;
mod report;
mod svg;

pub use drawing::{Drawing, ExportOptions, Shape, Shapes, build_drawing, entity_shapes, wall_drafts};
pub use dxf::write_dxf;
pub use pdf::{render_png, write_pdf};
pub use report::{write_csv, write_json};
pub use svg::write_svg;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Dxf,
    Svg,
    Pdf,
    Png,
    Json,
    Csv,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Dxf => "dxf",
            Format::Svg => "svg",
            Format::Pdf => "pdf",
            Format::Png => "png",
            Format::Json => "json",
            Format::Csv => "csv",
        }
    }
}

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("there is nothing to export with the current settings")]
    Empty,
    #[error("export failed: {0}")]
    Failed(String),
}

/// What was written, and what was left out and why.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExportReport {
    pub entities_exported: usize,
    pub entities_skipped: usize,
    pub warnings: Vec<String>,
    pub unit: String,
}

pub struct Export {
    pub bytes: Vec<u8>,
    pub report: ExportReport,
}

pub fn export(
    doc: &document_model::Document,
    format: Format,
    options: &ExportOptions,
) -> Result<Export, ExportError> {
    let (drawing, report) = build_drawing(doc, options);
    if drawing.shapes.is_empty() {
        return Err(ExportError::Empty);
    }
    let bytes = match format {
        Format::Dxf => write_dxf(&drawing).into_bytes(),
        Format::Svg => write_svg(&drawing).into_bytes(),
        Format::Pdf => write_pdf(&drawing),
        Format::Png => render_png(&drawing, options.png_width)?,
        Format::Json => write_json(doc, options).into_bytes(),
        Format::Csv => write_csv(doc).into_bytes(),
    };
    Ok(Export { bytes, report })
}
