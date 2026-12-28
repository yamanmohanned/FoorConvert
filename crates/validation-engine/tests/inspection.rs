use document_model::geom::{Point, Segment};
use document_model::{
    Calibration, Document, EntityKind, HostedSpan, IssueDecision, Method, Provenance, Reference, ReferenceKind,
    WallAxis,
};
use validation_engine::{Rule, Severity, summarise, validate};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn push(doc: &mut Document, kind: EntityKind, confidence: f64) -> document_model::EntityId {
    doc.push(kind, Provenance { method: Method::RasterCv, source_region: None }, Some(confidence))
}

fn wall(doc: &mut Document, a: Point, b: Point) -> document_model::EntityId {
    push(doc, EntityKind::Wall { axis: WallAxis::Line(Segment::new(a, b)), thickness: 20.0 }, 0.95)
}

/// A closed room with a 10 mm/unit scale.
fn room() -> Document {
    let mut doc = Document::default();
    let c = [p(0.0, 0.0), p(500.0, 0.0), p(500.0, 400.0), p(0.0, 400.0)];
    for i in 0..4 {
        wall(&mut doc, c[i], c[(i + 1) % 4]);
    }
    let outline = document_model::geom::Polygon::simple(c.to_vec());
    push(&mut doc, EntityKind::Room { outline, label: String::new() }, 1.0);
    doc.calibration = Calibration {
        references: vec![Reference { p1: c[0], p2: c[1], distance_mm: 5000.0, kind: ReferenceKind::Distance }],
    };
    doc
}

fn rules(doc: &Document) -> Vec<Rule> {
    validate(doc).iter().map(|i| i.rule).collect()
}

#[test]
fn a_clean_room_has_no_findings() {
    assert_eq!(rules(&room()), Vec::<Rule>::new());
}

#[test]
fn uncalibrated_drawings_are_flagged() {
    let mut doc = room();
    doc.calibration = Calibration::default();
    assert_eq!(rules(&doc), vec![Rule::Uncalibrated]);
}

#[test]
fn defects_are_found_and_located() {
    let mut doc = room();
    let stray = wall(&mut doc, p(600.0, 100.0), p(800.0, 100.0));
    let twin = wall(&mut doc, p(0.0, 1.0), p(500.0, 1.0));
    let span = HostedSpan { a: p(900.0, 900.0), b: p(1000.0, 900.0), thickness: 20.0, host: None };
    let orphan = push(&mut doc, EntityKind::Window { span }, 0.9);
    let weak = push(&mut doc, EntityKind::Line { a: p(50.0, 50.0), b: p(90.0, 90.0) }, 0.2);
    push(
        &mut doc,
        EntityKind::Dimension {
            p1: p(0.0, -40.0),
            p2: p(500.0, -40.0),
            offset: 0.0,
            stated_mm: Some(5600.0),
            label: "5600".into(),
        },
        0.8,
    );
    let issues = validate(&doc);
    let has = |rule, id| issues.iter().any(|i| i.rule == rule && i.entities.contains(&id));
    assert!(has(Rule::DisconnectedWall, stray));
    assert!(has(Rule::DuplicateGeometry, twin));
    assert!(has(Rule::UnhostedOpening, orphan));
    assert!(has(Rule::LowConfidence, weak));
    assert!(issues.iter().any(|i| i.rule == Rule::DimensionConflict));
    assert_eq!(issues[0].severity, Severity::Error);
    assert!(issues.iter().filter(|i| i.rule == Rule::DisconnectedWall).all(|i| i.location.is_some()));
}

#[test]
fn decisions_stick_until_the_geometry_changes() {
    let mut doc = room();
    let stray = wall(&mut doc, p(600.0, 100.0), p(800.0, 100.0));
    let first = validate(&doc);
    let key = first[0].key.clone();
    let open = summarise(&first).warnings;
    doc.issue_decisions.insert(key.clone(), IssueDecision::Dismissed);
    let after = validate(&doc);
    assert_eq!(after.iter().find(|i| i.key == key).and_then(|i| i.decision), Some(IssueDecision::Dismissed));
    assert_eq!(summarise(&after).warnings, open - 1);
    doc.entities.get_mut(&stray).expect("wall").kind =
        EntityKind::Wall { axis: WallAxis::Line(Segment::new(p(650.0, 150.0), p(850.0, 150.0))), thickness: 20.0 };
    assert!(validate(&doc).iter().all(|i| i.decision.is_none()));
}
