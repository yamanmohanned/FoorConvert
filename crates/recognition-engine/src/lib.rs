//! Semantic interpretation of geometric evidence: walls, hosted openings,
//! doors, windows, columns, stairs and rooms.
//!
//! Every classification is rule based and traceable to evidence; anything that
//! cannot be classified is kept as unclassified geometry.

mod emit;
mod features;
mod openings;
mod space;
mod walls;

pub use space::PlanEvidence;

use document_model::{Document, Method};
use geometry_engine::Tolerances;
use vectorization::Evidence;

/// Version of the rule pipeline, stored in every document.
pub const PIPELINE_VERSION: &str = "classical-1";

#[derive(Clone, Copy, Debug)]
pub struct RecognitionOptions {
    pub method: Method,
    /// Square walls that are within 1° of the dominant direction.
    pub orthogonalize: bool,
    pub detect_rooms: bool,
    /// Keep linework that could not be classified.
    pub keep_unclassified: bool,
    pub min_wall_thickness: Option<f64>,
    pub max_wall_thickness: Option<f64>,
}

impl Default for RecognitionOptions {
    fn default() -> Self {
        Self {
            method: Method::RasterCv,
            orthogonalize: true,
            detect_rooms: true,
            keep_unclassified: true,
            min_wall_thickness: None,
            max_wall_thickness: None,
        }
    }
}

/// Interpret `evidence` and append the recognised entities to `doc`.
/// `cancelled` is polled between stages.
pub fn recognize(
    evidence: &Evidence,
    options: &RecognitionOptions,
    doc: &mut Document,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), Cancelled> {
    let mut plan = PlanEvidence::new(evidence);
    let check = || if cancelled() { Err(Cancelled) } else { Ok(()) };
    let mut notes = Vec::new();

    let range = walls::thickness_range(&plan, options);
    let stairs = features::stairs(&mut plan);
    let mut found = walls::from_solid_faces(&plan, range);
    found.extend(walls::from_arc_faces(&plan, range));
    check()?;
    let double = walls::from_double_lines(&plan, range, &found);
    if !double.is_empty() {
        notes.push(format!("{} wall runs read from double-line (outline) walls.", double.len()));
    }
    found.extend(double);
    let curved = walls::from_double_arcs(&mut plan, range);
    found.extend(curved);
    let typical = walls::typical_thickness(&found).unwrap_or(range.0.max(8.0));
    let tol = Tolerances::for_thickness(typical);

    walls::merge(&plan, &mut found, &tol);
    if options.orthogonalize {
        walls::orthogonalize(&mut found);
    }
    walls::unify_thickness(&mut found);
    walls::recover_stubs(&mut plan, &mut found, &tol);
    walls::merge(&plan, &mut found, &tol);
    check()?;

    let mut openings = openings::between_collinear_walls(&mut plan, &mut found, &tol);
    topology_engine::snap_junctions(&mut found, &tol);
    openings.extend(openings::against_crossing_walls(&mut plan, &mut found, &tol));
    topology_engine::snap_junctions(&mut found, &tol);
    walls::drop_fragments(&mut found, &mut openings, &tol);
    openings.extend(openings::glazed_spans(&mut plan, &found));
    check()?;

    let columns = features::columns(&mut plan, &mut found, &mut openings, typical);
    features::consume_wall_linework(&mut plan, &found);
    let text_regions = features::text_regions(&plan);
    check()?;

    let rooms = if options.detect_rooms { topology_engine::find_rooms(&found, tol.snap) } else { Vec::new() };
    check()?;

    if text_regions > 0 && options.method == Method::RasterCv {
        notes.push(format!(
            "{text_regions} text regions were detected but not read (raster text recognition is not available)."
        ));
    }
    doc.recognition.pipeline_version = PIPELINE_VERSION.into();
    doc.recognition.wall_thickness = walls::typical_thickness(&found);
    emit::emit(doc, &plan, options, &found, &openings, columns, stairs, rooms, &mut notes);
    doc.recognition.notes.extend(notes);
    Ok(())
}

/// The caller asked for recognition to stop.
#[derive(Debug, PartialEq, Eq)]
pub struct Cancelled;
