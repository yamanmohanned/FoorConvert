//! End-to-end regression tests on small drawings generated in code.

mod common;

use std::f64::consts::{FRAC_PI_2, TAU};

use application_core::{ConvertOptions, Progress, SourceAsset, convert};
use common::{Sheet, solid_plan};
use document_model::{ColumnShape, Document, EntityKind, Hinge, WallAxis};

/// The same building drawn with outline walls.
fn outline_plan() -> Sheet {
    let mut s = Sheet::new();
    let h = |s: &mut Sheet, x0: f64, x1: f64, y: f64| s.line((x0, y), (x1, y));
    let v = |s: &mut Sheet, y0: f64, y1: f64, x: f64| s.line((x, y0), (x, y1));
    // Outer faces.
    h(&mut s, 100.0, 800.0, 101.0);
    h(&mut s, 100.0, 800.0, 549.0);
    v(&mut s, 101.0, 549.0, 101.0);
    v(&mut s, 101.0, 549.0, 799.0);
    // Inner faces, broken where the partition joins.
    for y in [119.0, 531.0] {
        h(&mut s, 119.0, 444.0, y);
        h(&mut s, 456.0, 781.0, y);
    }
    v(&mut s, 119.0, 531.0, 119.0);
    v(&mut s, 119.0, 531.0, 781.0);
    // Partition with its door gap.
    for x in [444.0, 456.0] {
        v(&mut s, 119.0, 250.0, x);
        v(&mut s, 350.0, 531.0, x);
    }
    h(&mut s, 444.0, 456.0, 250.0);
    h(&mut s, 444.0, 456.0, 350.0);
    s.line((450.0, 250.0), (550.0, 250.0));
    s.arc((450.0, 250.0), 100.0, 0.0, FRAC_PI_2);
    // Window: the faces run through, one line in the middle, jamb caps.
    h(&mut s, 200.0, 340.0, 110.0);
    v(&mut s, 101.0, 119.0, 200.0);
    v(&mut s, 101.0, 119.0, 340.0);
    s
}

fn count(doc: &Document, name: &str) -> usize {
    doc.entities.values().filter(|e| e.kind.type_name() == name).count()
}

fn walls(doc: &Document) -> Vec<(f64, f64)> {
    doc.entities
        .values()
        .filter_map(|e| match e.kind {
            EntityKind::Wall { axis: WallAxis::Line(s), thickness } => Some((s.length(), thickness)),
            _ => None,
        })
        .collect()
}

fn assert_two_rooms_door_and_window(doc: &Document) {
    assert_eq!(count(doc, "door"), 1, "{:?}", doc.recognition.notes);
    assert_eq!(count(doc, "window"), 1);
    assert_eq!(count(doc, "room"), 2);
    for e in doc.entities.values() {
        match &e.kind {
            EntityKind::Door { door } => {
                // Plan coordinates are y-up: the hinge is the upper jamb.
                let hinge = match door.hinge {
                    Hinge::A => door.span.a,
                    Hinge::B => door.span.b,
                };
                assert!((hinge.x - 450.0).abs() < 4.0, "{hinge:?}");
                assert!((hinge.y - 400.0).abs() < 4.0, "{hinge:?}");
                assert!((door.span.a.distance(door.span.b) - 100.0).abs() < 5.0);
                assert_eq!(door.open_angle_deg, 90.0);
            }
            EntityKind::Window { span } => {
                assert!((span.a.distance(span.b) - 140.0).abs() < 6.0, "{span:?}");
            }
            _ => {}
        }
    }
}

#[test]
fn solid_walls_with_door_and_window() {
    let doc = solid_plan().convert();
    assert_two_rooms_door_and_window(&doc);
    let walls = walls(&doc);
    assert!(walls.iter().any(|&(_, t)| (t - 20.0).abs() <= 2.0), "{walls:?}");
    assert!(walls.iter().any(|&(_, t)| (t - 12.0).abs() <= 2.0), "{walls:?}");
}

#[test]
fn outline_walls_with_door_and_window() {
    let doc = outline_plan().convert();
    assert_two_rooms_door_and_window(&doc);
}

#[test]
fn dimension_line_beside_a_facade_is_not_a_wall() {
    let mut s = solid_plan();
    s.line((100.0, 50.0), (800.0, 50.0));
    for x in [100.0, 800.0] {
        s.line((x - 9.0, 59.0), (x + 9.0, 41.0));
    }
    let doc = s.convert();
    assert!(walls(&doc).iter().all(|&(_, t)| t < 30.0), "{:?}", walls(&doc));
}

#[test]
fn round_column_and_stair_flight() {
    let mut s = solid_plan();
    s.dot(250.0, 420.0, 14.0);
    for i in 0..7 {
        let y = 180.0 + 28.0 * f64::from(i);
        s.line((620.0, y), (740.0, y));
    }
    let doc = s.convert();
    assert_eq!(count(&doc, "column"), 1);
    assert_eq!(count(&doc, "stair"), 1);
    let round = doc.entities.values().any(|e| {
        matches!(&e.kind, EntityKind::Column { column: ColumnShape::Round { radius, .. } } if (radius - 14.0).abs() < 2.0)
    });
    assert!(round);
}

#[test]
fn curved_outline_wall_is_an_arc_wall() {
    let mut s = Sheet::new();
    s.arc((450.0, 300.0), 200.0, 0.1 * TAU, 0.4 * TAU);
    s.arc((450.0, 300.0), 216.0, 0.1 * TAU, 0.4 * TAU);
    let doc = s.convert();
    let arc = doc.entities.values().find_map(|e| match e.kind {
        EntityKind::Wall { axis: WallAxis::Arc(a), thickness } => Some((a.radius, thickness)),
        _ => None,
    });
    let (radius, thickness) = arc.expect("arc wall");
    assert!((radius - 208.0).abs() < 4.0, "{radius}");
    assert!((thickness - 18.0).abs() < 4.0, "{thickness}");
}

#[test]
fn conversion_is_deterministic() {
    let sheet = solid_plan();
    let a = serde_json::to_string(&sheet.convert()).expect("serialize");
    let b = serde_json::to_string(&sheet.convert()).expect("serialize");
    assert_eq!(a, b);
}

#[test]
fn corner_between_two_windows_is_wall_not_a_column() {
    let mut s = solid_plan();
    // Openings in the top and right facades leave an L-shaped block between them.
    s.rect(560, 100, 750, 120, 255);
    s.rect(780, 150, 800, 300, 255);
    for d in [1.0, 10.0, 19.0] {
        s.line((560.0, 100.0 + d), (750.0, 100.0 + d));
        s.line((780.0 + d, 150.0), (780.0 + d, 300.0));
    }
    let doc = s.convert();
    assert_eq!(count(&doc, "column"), 0);
    assert_eq!(count(&doc, "window"), 3);
}

#[test]
fn double_door_whose_swings_run_into_a_label() {
    // Cut from a generated plan (seed 13, clean): the swings meet in the middle
    // and touch the room name, so no arc is fitted to them.
    let bytes = include_bytes!("fixtures/double-door.png").to_vec();
    let source = SourceAsset::new("double-door.png", bytes).expect("accept PNG");
    let doc = convert(&source, &ConvertOptions::default(), &Progress::silent()).expect("convert").document;
    let double = doc.entities.values().any(|e| matches!(&e.kind, EntityKind::Door { door } if door.leaves == 2));
    assert!(double, "{:?}", doc.recognition.notes);
    assert_eq!(count(&doc, "opening"), 0);
}

#[test]
fn offset_partitions_leave_no_opening_between_them() {
    let mut s = Sheet::new();
    // Outline walls: a long wall at y 300..316 met by a partition from above
    // and, a little further along, another from below.
    s.line((100.0, 300.0), (400.0, 300.0));
    s.line((416.0, 300.0), (700.0, 300.0));
    s.line((100.0, 316.0), (440.0, 316.0));
    s.line((456.0, 316.0), (700.0, 316.0));
    for x in [400.0, 416.0] {
        s.line((x, 100.0), (x, 300.0));
    }
    for x in [440.0, 456.0] {
        s.line((x, 316.0), (x, 550.0));
    }
    s.line((100.0, 100.0), (100.0, 550.0));
    s.line((116.0, 116.0), (116.0, 300.0));
    s.line((116.0, 316.0), (116.0, 534.0));
    s.line((700.0, 100.0), (700.0, 550.0));
    s.line((684.0, 116.0), (684.0, 300.0));
    s.line((684.0, 316.0), (684.0, 534.0));
    s.line((100.0, 100.0), (700.0, 100.0));
    s.line((116.0, 116.0), (400.0, 116.0));
    s.line((416.0, 116.0), (684.0, 116.0));
    s.line((100.0, 550.0), (700.0, 550.0));
    s.line((116.0, 534.0), (440.0, 534.0));
    s.line((456.0, 534.0), (684.0, 534.0));
    let doc = s.convert();
    assert_eq!(count(&doc, "opening"), 0, "{:?}", walls(&doc));
}
