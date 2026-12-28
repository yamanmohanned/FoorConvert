use document_model::geom::{Point, Segment, ring_centroid, ring_is_simple};
use document_model::{CalibrationStatus, Document, Entity, EntityId, EntityKind, ReviewState, WallAxis};

use crate::{Issue, Rule, Severity};

/// Confidence below which unreviewed geometry is flagged.
const LOW_CONFIDENCE: f64 = 0.6;
/// Plausible built wall thickness in millimetres.
const THICKNESS_MM: (f64, f64) = (40.0, 1000.0);
/// Plausible door or window width in millimetres.
const OPENING_MM: (f64, f64) = (300.0, 8000.0);
/// Relative difference between a stated and a measured dimension.
const DIMENSION_TOLERANCE: f64 = 0.02;

struct Wall {
    id: EntityId,
    axis: WallAxis,
    thickness: f64,
}

struct Out(Vec<Issue>);

impl Out {
    fn push(&mut self, rule: Rule, severity: Severity, entities: &[EntityId], at: Option<Point>, message: String) {
        let ids: Vec<String> = entities.iter().map(|e| e.0.to_string()).collect();
        // The location distinguishes several findings on the same entities and
        // makes a decision expire when the geometry moves.
        let place = at.map_or_else(String::new, |p| format!("@{:.0},{:.0}", p.x, p.y));
        self.0.push(Issue {
            key: format!("{rule:?}:{}{place}", ids.join("+")),
            rule,
            severity,
            message,
            entities: entities.to_vec(),
            location: at,
            decision: None,
        });
    }
}

fn centre(e: &Entity) -> Option<Point> {
    let b = e.kind.bbox();
    (!b.is_empty()).then(|| b.center())
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

pub(crate) fn run(doc: &Document) -> Vec<Issue> {
    let mut out = Out(Vec::new());
    let k = doc.calibration.mm_per_unit();
    let active: Vec<&Entity> = doc.active_entities().collect();
    let walls: Vec<Wall> = active
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Wall { axis, thickness } => Some(Wall { id: e.id, axis, thickness }),
            _ => None,
        })
        .collect();
    let typical = median(walls.iter().map(|w| w.thickness).collect()).unwrap_or(10.0);
    let snap = (0.25 * typical).max(2.0);

    invalid_and_self_intersecting(&active, &mut out);
    duplicates(&active, snap, &mut out);
    wall_topology(&walls, &active, snap, &mut out);
    wall_thickness(&walls, typical, k, &mut out);
    openings(doc, &active, snap, k, &mut out);
    confidence(&active, &mut out);
    calibration(doc, &active, k, &mut out);

    let unclassified: Vec<EntityId> =
        active.iter().filter(|e| e.layer == document_model::layers::UNCLASSIFIED).map(|e| e.id).collect();
    if !unclassified.is_empty() {
        out.push(
            Rule::Unclassified,
            Severity::Info,
            &unclassified,
            None,
            format!("{} items were kept as unclassified linework.", unclassified.len()),
        );
    }
    if walls.len() >= 3 && !active.iter().any(|e| matches!(e.kind, EntityKind::Room { .. })) {
        out.push(
            Rule::NoRooms,
            Severity::Info,
            &[],
            None,
            "The walls do not enclose any room; check for gaps.".into(),
        );
    }
    out.0
}

fn invalid_and_self_intersecting(active: &[&Entity], out: &mut Out) {
    for e in active {
        let b = e.kind.bbox();
        let degenerate = match &e.kind {
            EntityKind::Line { a, b } => a.distance(*b) < 1e-6,
            EntityKind::Wall { axis, thickness } => axis.length() < 1e-6 || !(*thickness > 0.0),
            EntityKind::Polyline { points, .. } => points.len() < 2,
            EntityKind::Circle { radius, .. } => !(*radius > 0.0),
            _ => false,
        };
        if degenerate || !(b.is_empty() || (b.min.is_finite() && b.max.is_finite())) {
            out.push(
                Rule::InvalidGeometry,
                Severity::Error,
                &[e.id],
                None,
                format!("This {} has invalid geometry and cannot be exported.", e.kind.type_name()),
            );
            continue;
        }
        let ring: Option<&[Point]> = match &e.kind {
            EntityKind::Room { outline, .. } => Some(&outline.outer),
            EntityKind::Polyline { points, closed: true } => Some(points),
            _ => None,
        };
        if let Some(ring) = ring
            && !ring_is_simple(ring)
        {
            out.push(
                Rule::SelfIntersection,
                Severity::Error,
                &[e.id],
                Some(ring_centroid(ring)),
                format!("The {} outline crosses itself.", e.kind.type_name()),
            );
        }
    }
}

fn duplicates(active: &[&Entity], snap: f64, out: &mut Out) {
    // Straight items that lie on top of each other, grouped by type.
    let items: Vec<(&Entity, Segment)> = active
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line { a, b } => Some((*e, Segment::new(*a, *b))),
            EntityKind::Wall { axis: WallAxis::Line(s), .. } => Some((*e, *s)),
            other => other.hosted().map(|h| (*e, h.segment())),
        })
        .collect();
    for (i, (a, s)) in items.iter().enumerate() {
        for (b, o) in &items[i + 1..] {
            let same_family = a.kind.hosted().is_some() == b.kind.hosted().is_some()
                && matches!(a.kind, EntityKind::Line { .. }) == matches!(b.kind, EntityKind::Line { .. });
            if !same_family || s.angle_between(o) > 0.02 {
                continue;
            }
            let off = s.line_distance(o.a).max(s.line_distance(o.b));
            if off <= snap / 2.0 && s.overlap_length(o) >= 0.8 * s.length().min(o.length()) {
                out.push(
                    Rule::DuplicateGeometry,
                    Severity::Warning,
                    &[a.id, b.id],
                    Some(o.midpoint()),
                    format!("A {} and a {} overlap.", a.kind.type_name(), b.kind.type_name()),
                );
            }
        }
    }
}

fn wall_topology(walls: &[Wall], active: &[&Entity], snap: f64, out: &mut Out) {
    for (i, w) in walls.iter().enumerate() {
        for end in [w.axis.start(), w.axis.end()] {
            let joined =
                walls.iter().enumerate().any(|(j, o)| i != j && o.axis.distance_to(end) <= o.thickness / 2.0 + snap)
                    || active.iter().any(|e| match &e.kind {
                        EntityKind::Column { .. } => e.kind.bbox().expanded(snap).contains(end),
                        other => other.hosted().is_some_and(|h| h.segment().distance_to(end) <= snap),
                    });
            if !joined {
                out.push(
                    Rule::DisconnectedWall,
                    Severity::Warning,
                    &[w.id],
                    Some(end),
                    "This wall end is not connected to anything.".into(),
                );
            }
        }
    }
    for (i, a) in walls.iter().enumerate() {
        for b in &walls[i + 1..] {
            let (WallAxis::Line(s), WallAxis::Line(o)) = (a.axis, b.axis) else { continue };
            let Some(x) = s.intersection(&o) else { continue };
            let interior = |seg: Segment, t: f64| x.distance(seg.a) > t && x.distance(seg.b) > t;
            if s.angle_between(&o) > 0.1 && interior(s, b.thickness) && interior(o, a.thickness) {
                out.push(
                    Rule::CrossingWalls,
                    Severity::Info,
                    &[a.id, b.id],
                    Some(x),
                    "Two walls cross without ending at the junction.".into(),
                );
            }
        }
    }
}

fn wall_thickness(walls: &[Wall], typical: f64, k: Option<f64>, out: &mut Out) {
    for w in walls {
        let mid = match w.axis {
            WallAxis::Line(s) => s.midpoint(),
            WallAxis::Arc(a) => a.mid_point(),
        };
        let message = match k {
            Some(k) => {
                let mm = w.thickness * k;
                (!(THICKNESS_MM.0..=THICKNESS_MM.1).contains(&mm))
                    .then(|| format!("Wall thickness of {mm:.0} mm is implausible."))
            }
            None => (w.thickness > 3.5 * typical || w.thickness < typical / 3.5)
                .then(|| "Wall thickness differs strongly from the other walls.".to_string()),
        };
        if let Some(message) = message {
            out.push(Rule::WallThickness, Severity::Warning, &[w.id], Some(mid), message);
        }
    }
}

fn openings(doc: &Document, active: &[&Entity], snap: f64, k: Option<f64>, out: &mut Out) {
    for e in active {
        let Some(span) = e.kind.hosted() else { continue };
        let at = Some(span.midpoint());
        let hosted = span.host.and_then(|id| doc.entity(id)).is_some_and(|host| match host.kind {
            EntityKind::Wall { axis, thickness } if host.review != ReviewState::Rejected => {
                [span.a, span.b].iter().all(|&p| axis.distance_to(p) <= thickness / 2.0 + snap)
            }
            _ => false,
        });
        if !hosted {
            out.push(
                Rule::UnhostedOpening,
                Severity::Error,
                &[e.id],
                at,
                format!("This {} is not attached to a wall.", e.kind.type_name()),
            );
        }
        if let Some(k) = k {
            let mm = span.width() * k;
            if !(OPENING_MM.0..=OPENING_MM.1).contains(&mm) {
                out.push(
                    Rule::OpeningWidth,
                    Severity::Warning,
                    &[e.id],
                    at,
                    format!("{} width of {mm:.0} mm is implausible.", capitalised(e.kind.type_name())),
                );
            }
        }
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_ascii_uppercase().to_string() + c.as_str())
}

fn confidence(active: &[&Entity], out: &mut Out) {
    for e in active {
        if e.review == ReviewState::Unreviewed
            && let Some(c) = e.confidence
            && c < LOW_CONFIDENCE
        {
            out.push(
                Rule::LowConfidence,
                Severity::Warning,
                &[e.id],
                centre(e),
                format!("The {} was recognised with little supporting evidence.", e.kind.type_name()),
            );
        }
    }
}

fn calibration(doc: &Document, active: &[&Entity], k: Option<f64>, out: &mut Out) {
    let Some(k) = k else {
        out.push(
            Rule::Uncalibrated,
            Severity::Warning,
            &[],
            None,
            "No scale is set. Sizes are in source pixels, not real units.".into(),
        );
        return;
    };
    if doc.calibration.status() == CalibrationStatus::Inconsistent {
        let worst = doc.calibration.max_relative_residual().unwrap_or(0.0);
        out.push(
            Rule::CalibrationConflict,
            Severity::Warning,
            &[],
            None,
            format!("The scale references disagree by up to {:.1}%.", worst * 100.0),
        );
    }
    for e in active {
        if let EntityKind::Dimension { p1, p2, stated_mm: Some(stated), .. } = &e.kind {
            let measured = p1.distance(*p2) * k;
            if ((measured - stated) / stated).abs() > DIMENSION_TOLERANCE {
                out.push(
                    Rule::DimensionConflict,
                    Severity::Warning,
                    &[e.id],
                    Some(p1.midpoint(*p2)),
                    format!("Stated {stated:.0} mm but the geometry measures {measured:.0} mm."),
                );
            }
        }
    }
}
