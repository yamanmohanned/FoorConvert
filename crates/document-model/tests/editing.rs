use document_model::geom::{Point, Segment};
use document_model::*;
use proptest::prelude::*;

fn wall(x0: f64, y0: f64, x1: f64, y1: f64) -> EntityKind {
    EntityKind::Wall { axis: WallAxis::Line(Segment::new(Point::new(x0, y0), Point::new(x1, y1))), thickness: 10.0 }
}

#[test]
fn failed_transaction_leaves_no_trace() {
    let mut ed = Editor::default();
    let a = ed.transact("add", |t| t.add(wall(0.0, 0.0, 100.0, 0.0))).unwrap();
    let before = ed.doc().clone();
    let err = ed.transact("bad", |t| {
        t.remove(a)?;
        t.add(wall(5.0, 5.0, 5.0, 5.0))
    });
    assert!(err.is_err());
    assert_eq!(ed.doc(), &before);
}

#[test]
fn locked_layers_reject_edits() {
    let mut ed = Editor::default();
    let a = ed.transact("add", |t| t.add(wall(0.0, 0.0, 100.0, 0.0))).unwrap();
    ed.transact("lock", |t| t.set_layer_state(layers::WALL, true, true)).unwrap();
    assert_eq!(ed.transact("del", |t| t.remove(a)), Err(EditError::Locked(layers::WALL.into())));
}

#[test]
fn ids_are_never_reused_after_undo() {
    let mut ed = Editor::default();
    let a = ed.transact("add", |t| t.add(wall(0.0, 0.0, 100.0, 0.0))).unwrap();
    ed.undo();
    let b = ed.transact("add", |t| t.add(wall(0.0, 0.0, 50.0, 0.0))).unwrap();
    assert_ne!(a, b);
}

#[test]
fn calibration_least_squares_and_status() {
    let r = |len: f64, mm: f64| Reference {
        p1: Point::ZERO,
        p2: Point::new(len, 0.0),
        distance_mm: mm,
        kind: ReferenceKind::Distance,
    };
    let mut c = Calibration::default();
    assert_eq!(c.status(), CalibrationStatus::Uncalibrated);
    assert_eq!(c.mm_per_unit(), None);
    c.references.push(r(100.0, 1000.0));
    assert_eq!(c.status(), CalibrationStatus::SingleReference);
    assert_eq!(c.mm_per_unit(), Some(10.0));
    c.references.push(r(200.0, 2001.0));
    assert_eq!(c.status(), CalibrationStatus::Consistent);
    c.references.push(r(100.0, 1200.0));
    assert_eq!(c.status(), CalibrationStatus::Inconsistent);
}

#[test]
fn door_arc_ends_at_jambs() {
    let span = HostedSpan { a: Point::new(0.0, 0.0), b: Point::new(90.0, 0.0), thickness: 10.0, host: None };
    for hinge in [Hinge::A, Hinge::B] {
        for swing in [1i8, -1] {
            let door = Door { span, hinge, swing, leaves: 1, open_angle_deg: 90.0 };
            let (leaf, arc) = door.leaf_geometry()[0];
            let (h, other) = if hinge == Hinge::A { (span.a, span.b) } else { (span.b, span.a) };
            assert!(leaf.a.distance(h) < 1e-9);
            assert!(leaf.b.y * f64::from(swing) > 89.0, "{hinge:?} {swing} tip {:?}", leaf.b);
            let ends = [arc.start_point(), arc.end_point()];
            assert!(ends.iter().any(|p| p.distance(other) < 1e-9), "arc must reach the other jamb");
            assert!(ends.iter().any(|p| p.distance(leaf.b) < 1e-9));
        }
    }
}

#[derive(Debug, Clone)]
enum Op {
    Add(f64),
    Move(usize, f64),
    Remove(usize),
    Lock(bool),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (1.0..1000.0f64).prop_map(Op::Add),
        (any::<usize>(), -50.0..50.0f64).prop_map(|(i, d)| Op::Move(i, d)),
        any::<usize>().prop_map(Op::Remove),
        any::<bool>().prop_map(Op::Lock),
    ]
}

proptest! {
    /// Undoing everything restores the initial drawing; redoing restores the final one.
    #[test]
    fn undo_redo_is_exact(ops in prop::collection::vec(op(), 0..40)) {
        let mut ed = Editor::default();
        let initial = ed.doc().clone();
        for o in ops {
            let ids: Vec<EntityId> = ed.doc().entities.keys().copied().collect();
            let _ = ed.transact("op", |t| match o {
                Op::Add(x) => t.add(wall(0.0, x, x, x)).map(|_| ()),
                Op::Move(i, d) if !ids.is_empty() => t.update(ids[i % ids.len()], |e| {
                    e.kind.map_points(&|p| p + Point::new(d, d), 0.0)
                }),
                Op::Remove(i) if !ids.is_empty() => t.remove(ids[i % ids.len()]),
                Op::Lock(l) => t.set_layer_state(layers::WALL, true, l),
                _ => Ok(()),
            });
        }
        let last = ed.doc().clone();
        while ed.undo() {}
        let mut restored = ed.doc().clone();
        restored.next_id = initial.next_id;
        prop_assert_eq!(restored, initial);
        while ed.redo() {}
        prop_assert_eq!(ed.doc(), &last);
    }

    #[test]
    fn json_round_trip_is_bit_exact(x in -1e7..1e7f64, y in -1e7..1e7f64) {
        let mut doc = Document::default();
        doc.push(wall(x, y, x + 1234.5678901, y / 3.0), Provenance::default(), Some(0.1 + 0.2));
        let json = serde_json::to_string(&doc).unwrap();
        let back: Document = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(back, doc);
    }
}
