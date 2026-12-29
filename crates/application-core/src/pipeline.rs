//! Source → preprocessing → vectorization → recognition → document.

use std::time::Instant;

use document_model::geom::{Point, Segment};
use document_model::{Document, EntityKind, Method, PreprocessParams, Provenance, SourceFormat, SourceInfo};
use image_processing::{GrayImage, Mask, Preprocessed, preprocess};
use pdf_import::{PageKind, VectorPage};
use recognition_engine::{RecognitionOptions, recognize};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use vectorization::{Evidence, VectorizeOptions, from_vectors, vectorize_raster};

use crate::dimensions::{dimension_line, parse_dimension};
use crate::raster_text;
use crate::source::{SourceAsset, SourceError};

#[derive(Debug, Error)]
pub enum ConvertError {
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error("the conversion was cancelled")]
    Cancelled,
    #[error("no linework was found; check the threshold setting or crop to the drawing")]
    Blank,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ConvertOptions {
    pub page: u32,
    pub dpi: f64,
    pub preprocess: PreprocessParams,
    pub detect_rooms: bool,
    pub orthogonalize: bool,
    pub keep_unclassified: bool,
    /// Use native PDF paths when the page has them.
    pub use_vectors: bool,
    /// Read dimension values and room names from the pixels of raster sources.
    pub read_text: bool,
    pub min_wall_thickness: Option<f64>,
    pub max_wall_thickness: Option<f64>,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            page: 0,
            dpi: pdf_import::DEFAULT_DPI,
            preprocess: PreprocessParams::default(),
            detect_rooms: true,
            orthogonalize: true,
            keep_unclassified: true,
            use_vectors: true,
            read_text: true,
            min_wall_thickness: None,
            max_wall_thickness: None,
        }
    }
}

/// Progress callback and cooperative cancellation.
pub struct Progress<'a> {
    pub report: &'a dyn Fn(&str, f64),
    pub cancelled: &'a dyn Fn() -> bool,
}

impl Progress<'_> {
    pub fn silent() -> Progress<'static> {
        Progress { report: &|_, _| {}, cancelled: &|| false }
    }

    fn stage(&self, name: &str, fraction: f64) -> Result<(), ConvertError> {
        if (self.cancelled)() {
            return Err(ConvertError::Cancelled);
        }
        (self.report)(name, fraction);
        Ok(())
    }
}

pub struct Converted {
    pub document: Document,
    /// Preprocessed image shown under the vectors.
    pub working: GrayImage,
    /// Stage name and milliseconds.
    pub timings: Vec<(&'static str, f64)>,
}

/// Source pixels of a vector page stay comparable after preprocessing.
fn transform_page(page: &mut VectorPage, p: &Preprocessed) {
    let h = p.source_to_working;
    for path in &mut page.paths {
        for (points, _) in &mut path.subpaths {
            points.iter_mut().for_each(|q| *q = h.apply(*q));
        }
    }
    for t in &mut page.texts {
        t.origin = h.apply(t.origin);
        t.end = h.apply(t.end);
    }
}

/// Raster evidence for content that the PDF paths do not explain (scans
/// placed on a vector sheet), merged without duplicating the vector part.
fn add_raster_content(evidence: &mut Evidence, ink: &Mask) {
    let covered = evidence.ink.dilate(1.0);
    let mut vector_only = Mask::new(ink.width, ink.height);
    for l in &evidence.lines {
        let n = (l.segment.length().ceil() as usize).max(1);
        for i in 0..=n {
            let q = l.segment.point_at(i as f64 / n as f64);
            vector_only.set(q.x.max(0.0) as usize, q.y.max(0.0) as usize, true);
        }
    }
    let explained = vector_only.dilate((evidence.stroke.thin + 2.0) as f32).or(&evidence.solid.dilate(3.0));
    let rest = ink.and_not(&explained);
    if rest.count() < 500 {
        return;
    }
    let extra = vectorize_raster(&rest, VectorizeOptions::default());
    evidence.faces.extend(extra.faces);
    evidence.arc_faces.extend(extra.arc_faces);
    evidence.lines.extend(extra.lines);
    evidence.arcs.extend(extra.arcs);
    evidence.blobs.extend(extra.blobs);
    evidence.solid = evidence.solid.or(&extra.solid);
    evidence.ink = covered.or(ink);
}

/// Text layer of a vector page: dimensions, room labels and other text.
fn add_texts(doc: &mut Document, page: &VectorPage, height: f64) {
    let flip = |p: Point| Point::new(p.x, height - p.y);
    let provenance = |a: Point, b: Point, size: f64| Provenance {
        method: Method::VectorPdf,
        source_region: Some(document_model::geom::BBox::from_points([a, b, a - Point::new(0.0, size)])),
    };
    // Unclassified linework is the pool of possible dimension lines.
    let pool: Vec<(u64, Segment)> = doc
        .entities
        .values()
        .filter_map(|e| match e.kind {
            EntityKind::Line { a, b } => Some((e.id.0, Segment::new(a, b))),
            _ => None,
        })
        .collect();
    let segments: Vec<Segment> = pool.iter().map(|p| p.1).collect();
    let mut used = std::collections::HashSet::new();
    for t in &page.texts {
        let (a, b) = (flip(t.origin), flip(t.end));
        let baseline = (b - a).normalized();
        let width = a.distance(b);
        let center = a.midpoint(b) + baseline.perp() * (t.size * 0.36);
        if let Some(mm) = parse_dimension(&t.text)
            && let Some(i) = dimension_line(center, baseline, t.size, width, &segments)
            && used.insert(pool[i].0)
        {
            let line = segments[i];
            let kind = EntityKind::Dimension {
                p1: line.a,
                p2: line.b,
                offset: 0.0,
                stated_mm: Some(mm),
                label: t.text.clone(),
            };
            doc.entities.remove(&document_model::EntityId(pool[i].0));
            doc.push(kind, provenance(t.origin, t.end, t.size), Some(0.8));
            continue;
        }
        let room = doc.entities.values_mut().find(|e| match &e.kind {
            EntityKind::Room { outline, .. } => outline.contains(center),
            _ => false,
        });
        if let Some(e) = room
            && let EntityKind::Room { label, .. } = &mut e.kind
            && label.is_empty()
            && t.text.chars().any(char::is_alphabetic)
        {
            *label = t.text.clone();
            continue;
        }
        let kind = EntityKind::Text {
            anchor: a,
            height: t.size * 0.72,
            rotation_deg: baseline.angle().to_degrees(),
            content: t.text.clone(),
        };
        doc.push(kind, provenance(t.origin, t.end, t.size), Some(1.0));
    }
}

/// Run the whole conversion for one page of a source.
pub fn convert(
    source: &SourceAsset,
    options: &ConvertOptions,
    progress: &Progress,
) -> Result<Converted, ConvertError> {
    let mut timings = Vec::new();
    let mut clock = Instant::now();
    let mut lap = |name: &'static str, timings: &mut Vec<(&'static str, f64)>| {
        timings.push((name, clock.elapsed().as_secs_f64() * 1000.0));
        clock = Instant::now();
    };

    progress.stage("Decoding source", 0.02)?;
    let loaded = source.raster(options.page, options.dpi)?;
    let source_gray = loaded.gray();
    lap("decode", &mut timings);

    progress.stage("Preprocessing", 0.15)?;
    let mut params = options.preprocess.clone();
    let is_pdf = source.format == SourceFormat::Pdf;
    let page_kind = is_pdf.then(|| source.pages.get(options.page as usize).map(|p| p.kind)).flatten();
    let use_vectors = options.use_vectors && matches!(page_kind, Some(PageKind::Vector | PageKind::Mixed));
    if use_vectors {
        // A vector page is already straight and evenly lit.
        params.auto_deskew = false;
        params.normalize_background = false;
        params.denoise = false;
        params.min_component_px = 1;
        params.fill_hatching = false;
        params.correct_photo = false;
    }
    let pre = preprocess(&source_gray, &params);
    lap("preprocess", &mut timings);

    progress.stage("Vectorizing", 0.35)?;
    let mut vector_page = None;
    let evidence = if use_vectors {
        let mut page =
            pdf_import::extract_page(&source.bytes, options.page, options.dpi).map_err(SourceError::from)?;
        transform_page(&mut page, &pre);
        let mut evidence = from_vectors(&page, &pre.ink);
        if page_kind == Some(PageKind::Mixed) {
            add_raster_content(&mut evidence, &pre.ink);
        }
        vector_page = Some(page);
        evidence
    } else {
        if pre.ink.count() < 20 {
            return Err(ConvertError::Blank);
        }
        vectorize_raster(&pre.ink, VectorizeOptions::default())
    };
    lap("vectorize", &mut timings);

    progress.stage("Recognizing elements", 0.65)?;
    let mut document = Document {
        name: source.file_name.rsplit_once('.').map_or(source.file_name.as_str(), |x| x.0).to_string(),
        source: Some(SourceInfo {
            file_name: source.file_name.clone(),
            sha256: source.sha256.clone(),
            format: source.format,
            page: options.page,
            dpi: is_pdf.then_some(options.dpi),
            width: source_gray.width(),
            height: source_gray.height(),
        }),
        preprocessing: params.clone(),
        source_to_working: pre.source_to_working,
        working_size: (pre.gray.width(), pre.gray.height()),
        ..Default::default()
    };
    document.recognition.notes = pre.notes.clone();
    let recognition = RecognitionOptions {
        method: if use_vectors { Method::VectorPdf } else { Method::RasterCv },
        orthogonalize: options.orthogonalize,
        detect_rooms: options.detect_rooms,
        keep_unclassified: options.keep_unclassified,
        min_wall_thickness: options.min_wall_thickness,
        max_wall_thickness: options.max_wall_thickness,
    };
    recognize(&evidence, &recognition, &mut document, progress.cancelled).map_err(|_| ConvertError::Cancelled)?;
    if let Some(page) = &vector_page {
        add_texts(&mut document, page, f64::from(pre.gray.height()));
        if page.truncated {
            document
                .recognition
                .notes
                .push("The page has more paths than the import limit; some were skipped.".into());
        }
    }
    lap("recognize", &mut timings);
    if options.read_text && !use_vectors {
        progress.stage("Reading text", 0.85)?;
        raster_text::read(&mut document, &evidence.glyphs, &pre.gray, progress)?;
        lap("read text", &mut timings);
    }
    progress.stage("Done", 1.0)?;
    Ok(Converted { document, working: pre.gray, timings })
}
