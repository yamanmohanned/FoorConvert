//! Turn the reconstruction into document entities with provenance.

use document_model::{ColumnShape, Document, Door, EntityKind, HostedSpan, Method, Provenance};
use geometry_engine::{BBox, Segment};
use topology_engine::{Room, WallDraft};

use crate::openings::{Opening, OpeningKind};
use crate::{PlanEvidence, RecognitionOptions};

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit(
    doc: &mut Document,
    plan: &PlanEvidence,
    options: &RecognitionOptions,
    walls: &[WallDraft],
    openings: &[Opening],
    columns: Vec<(ColumnShape, f64)>,
    stairs: Vec<Vec<Segment>>,
    rooms: Vec<Room>,
    notes: &mut Vec<String>,
) {
    let height = plan.height;
    // Provenance regions are stored in working-image pixels (y down).
    let prov = |method: Method, kind: &EntityKind| {
        let b = kind.bbox();
        let region = BBox::from_points([
            geometry_engine::Point::new(b.min.x, height - b.max.y),
            geometry_engine::Point::new(b.max.x, height - b.min.y),
        ]);
        Provenance { method, source_region: Some(region) }
    };
    let add = |doc: &mut Document, method: Method, kind: EntityKind, confidence: Option<f64>| {
        let p = prov(method, &kind);
        doc.push(kind, p, confidence.map(|c| (c * 100.0).round() / 100.0))
    };

    let wall_ids: Vec<_> = walls
        .iter()
        .map(|w| {
            add(doc, options.method, EntityKind::Wall { axis: w.axis, thickness: w.thickness }, Some(w.confidence))
        })
        .collect();
    for o in openings {
        let host = &walls[o.wall];
        let span = HostedSpan { a: o.a, b: o.b, thickness: host.thickness, host: Some(wall_ids[o.wall]) };
        let kind = match o.kind {
            OpeningKind::Door { hinge, swing, leaves, open_angle_deg } => {
                EntityKind::Door { door: Door { span, hinge, swing, leaves, open_angle_deg } }
            }
            OpeningKind::Window => EntityKind::Window { span },
            OpeningKind::Plain => EntityKind::Opening { span },
        };
        add(doc, options.method, kind, Some(o.confidence));
    }
    for (column, confidence) in columns {
        add(doc, options.method, EntityKind::Column { column }, Some(confidence));
    }
    for treads in stairs {
        let confidence = (treads.len() as f64 / 10.0).clamp(0.5, 0.9);
        add(doc, options.method, EntityKind::Stair { treads }, Some(confidence));
    }
    for room in rooms {
        add(doc, Method::Derived, EntityKind::Room { outline: room.outline, label: String::new() }, None);
    }

    if options.keep_unclassified {
        let min_len = (4.0 * plan.stroke_thin).max(9.0);
        let mut short = 0;
        for (i, l) in plan.lines.iter().enumerate() {
            if plan.line_used[i] {
                continue;
            }
            if l.segment.length() < min_len {
                short += 1;
                continue;
            }
            add(doc, options.method, EntityKind::Line { a: l.segment.a, b: l.segment.b }, None);
        }
        for (i, a) in plan.arcs.iter().enumerate() {
            if !plan.arc_used[i] && a.length() >= min_len {
                add(doc, options.method, EntityKind::Arc { arc: *a }, None);
            }
        }
        if short > 0 {
            notes.push(format!("{short} marks shorter than {min_len:.0} px were not turned into geometry."));
        }
    }
}
