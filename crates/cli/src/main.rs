//! Headless conversion, used for batch work, testing and benchmarking.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use application_core::{ConvertOptions, Progress, SourceAsset, convert};
use cad_export::{ExportOptions, Format, export};
use clap::Parser;
use document_model::geom::Point;
use document_model::{Calibration, Reference, ReferenceKind, Unit};

#[derive(Parser)]
#[command(version, about = "Convert architectural floor plans to editable geometry")]
struct Args {
    /// PNG, JPEG, TIFF, BMP or PDF file.
    input: PathBuf,
    /// Output files; the format follows the extension (dxf, svg, pdf, png, json, csv).
    #[arg(short, long, required = true)]
    output: Vec<PathBuf>,
    /// PDF page, starting at 1.
    #[arg(long, default_value_t = 1)]
    page: u32,
    /// PDF rasterisation resolution.
    #[arg(long, default_value_t = 200.0)]
    dpi: f64,
    /// Calibration as millimetres per source pixel.
    #[arg(long)]
    mm_per_px: Option<f64>,
    /// Export unit: mm, cm, m, in or ft.
    #[arg(long, default_value = "mm")]
    unit: String,
    /// Keep a slightly turned image as it is.
    #[arg(long)]
    no_deskew: bool,
    /// Do not correct photographs (surroundings of the sheet, camera angle).
    #[arg(long)]
    no_photo_correction: bool,
    #[arg(long)]
    no_rooms: bool,
    /// Do not read dimension values and room names from images.
    #[arg(long)]
    no_text: bool,
    /// Ignore native PDF paths and use the rendered page.
    #[arg(long)]
    raster_only: bool,
    /// Print stage timings as JSON.
    #[arg(long)]
    timings: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let bytes = std::fs::read(&args.input).with_context(|| format!("cannot read {}", args.input.display()))?;
    let name = args.input.file_name().and_then(|n| n.to_str()).unwrap_or("source");
    let source = SourceAsset::new(name, bytes)?;
    if args.page == 0 {
        bail!("pages are numbered from 1");
    }
    let mut options = ConvertOptions {
        page: args.page - 1,
        dpi: args.dpi,
        detect_rooms: !args.no_rooms,
        use_vectors: !args.raster_only,
        read_text: !args.no_text,
        ..Default::default()
    };
    options.preprocess.auto_deskew = !args.no_deskew;
    options.preprocess.correct_photo = !args.no_photo_correction;
    let mut converted = convert(&source, &options, &Progress::silent())?;
    let doc = &mut converted.document;
    if let Some(k) = args.mm_per_px {
        if !(k.is_finite() && k > 0.0) {
            bail!("--mm-per-px must be positive");
        }
        doc.calibration = Calibration {
            references: vec![Reference {
                p1: Point::ZERO,
                p2: Point::new(1000.0, 0.0),
                distance_mm: 1000.0 * k,
                kind: ReferenceKind::Distance,
            }],
        };
    }
    let unit: Unit = serde_json::from_value(serde_json::Value::String(args.unit.clone()))
        .with_context(|| format!("unknown unit '{}'", args.unit))?;
    let export_options = ExportOptions { unit: Some(unit), ..Default::default() };
    for path in &args.output {
        let format = path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|e| serde_json::from_value::<Format>(serde_json::Value::String(e.to_lowercase())).ok())
            .with_context(|| format!("unsupported output type: {}", path.display()))?;
        let result = export(doc, format, &export_options)?;
        std::fs::write(path, result.bytes).with_context(|| format!("cannot write {}", path.display()))?;
        println!("{}: {} entities ({})", path.display(), result.report.entities_exported, result.report.unit);
        for w in &result.report.warnings {
            println!("  warning: {w}");
        }
    }
    for note in &doc.recognition.notes {
        println!("note: {note}");
    }
    let mut counts = std::collections::BTreeMap::new();
    for e in doc.entities.values() {
        *counts.entry(e.kind.type_name()).or_insert(0) += 1;
    }
    println!("found: {}", serde_json::to_string(&counts)?);
    if args.timings {
        println!("timings_ms: {}", serde_json::to_string(&converted.timings)?);
    }
    Ok(())
}
