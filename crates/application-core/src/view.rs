//! The read model of the workspace. All display geometry is produced here from
//! the authoritative document with the same primitives the exporters use, so
//! what is on screen is what is exported.

use cad_export::{Shape, entity_shapes, wall_drafts};
use document_model::geom::{BBox, Polygon, Tolerances};
use document_model::{
    CalibrationStatus, Document, Editor, Entity, EntityKind, Layer, Method, Reference, ReviewState,
    SourceInfo, Unit, WallAxis,
};
use serde::Serialize;
use topology_engine::wall_bodies;
use validation_engine::{Issue, Summary, summarise, validate};

#[derive(Serialize)]
pub struct EntityView {
    pub id: u64,
    pub kind: &'static str,
    pub layer: String,
    pub confidence: Option<f64>,
    pub review: ReviewState,
    pub user_modified: bool,
    pub method: Method,
    pub bbox: Option<BBox>,
    /// Plan coordinates, y up.
    pub shapes: Vec<Shape>,
    /// The semantic data, for the property inspector.
    pub data: EntityKind,
    /// Lengths and areas in plan units.
    pub length: Option<f64>,
    pub width: Option<f64>,
    pub area: Option<f64>,
}

#[derive(Serialize)]
pub struct DocumentView {
    pub version: u64,
    pub name: String,
    pub source: Option<SourceInfo>,
    pub working_size: (u32, u32),
    pub mm_per_unit: Option<f64>,
    pub calibration_status: CalibrationStatus,
    pub references: Vec<Reference>,
    /// Misfit of each reference against the fitted scale.
    pub residuals_mm: Vec<f64>,
    pub display_unit: Unit,
    pub layers: Vec<Layer>,
    pub entities: Vec<EntityView>,
    /// Joined wall boundaries with openings cut out.
    pub wall_bodies: Vec<Polygon>,
    pub issues: Vec<Issue>,
    pub summary: Summary,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    pub notes: Vec<String>,
    pub dirty: bool,
}

/// Label height in plan units, proportionate to the drawing.
fn text_height(doc: &Document) -> f64 {
    doc.recognition
        .wall_thickness
        .map_or_else(|| (f64::from(doc.working_size.0.max(doc.working_size.1)) / 110.0).max(8.0), |t| t * 0.7)
}

fn entity_view(e: &Entity, mm_per_unit: Option<f64>, text_height: f64) -> EntityView {
    let shapes = entity_shapes(e, mm_per_unit, text_height).into_iter().map(|x| x.1).collect();
    let bbox = e.kind.bbox();
    let (length, width, area) = match &e.kind {
        EntityKind::Wall { axis, thickness } => (Some(axis.length()), Some(*thickness), None),
        EntityKind::Line { a, b } => (Some(a.distance(*b)), None, None),
        EntityKind::Arc { arc } => (Some(arc.length()), None, None),
        EntityKind::Circle { radius, .. } => (None, Some(radius * 2.0), None),
        EntityKind::Room { outline, .. } => (None, None, Some(outline.area())),
        EntityKind::Dimension { p1, p2, .. } => (Some(p1.distance(*p2)), None, None),
        other => (None, other.hosted().map(|h| h.width()), None),
    };
    EntityView {
        id: e.id.0,
        kind: e.kind.type_name(),
        layer: e.layer.clone(),
        confidence: e.confidence,
        review: e.review,
        user_modified: e.user_modified,
        method: e.provenance.method,
        bbox: (!bbox.is_empty()).then_some(bbox),
        shapes,
        data: e.kind.clone(),
        length,
        width,
        area,
    }
}

fn bodies(doc: &Document) -> Vec<Polygon> {
    let (walls, _) = wall_drafts(doc.active_entities());
    let cuts: Vec<Polygon> = doc.active_entities().filter_map(|e| e.kind.hosted().map(|h| h.cut_polygon())).collect();
    let typical = doc
        .recognition
        .wall_thickness
        .unwrap_or_else(|| walls.iter().find(|w| matches!(w.axis, WallAxis::Line(_))).map_or(10.0, |w| w.thickness));
    wall_bodies(&walls, &cuts, Tolerances::for_thickness(typical).snap)
}

pub fn document_view(editor: &Editor, dirty: bool) -> DocumentView {
    let doc = editor.doc();
    let mm_per_unit = doc.calibration.mm_per_unit();
    let height = text_height(doc);
    let issues = validate(doc);
    DocumentView {
        version: editor.version(),
        name: doc.name.clone(),
        source: doc.source.clone(),
        working_size: doc.working_size,
        mm_per_unit,
        calibration_status: doc.calibration.status(),
        references: doc.calibration.references.clone(),
        residuals_mm: doc.calibration.residuals_mm(),
        display_unit: doc.display_unit,
        layers: doc.layers.clone(),
        entities: doc.entities.values().map(|e| entity_view(e, mm_per_unit, height)).collect(),
        wall_bodies: bodies(doc),
        summary: summarise(&issues),
        issues,
        undo_label: editor.undo_label().map(str::to_string),
        redo_label: editor.redo_label().map(str::to_string),
        notes: doc.recognition.notes.clone(),
        dirty,
    }
}
