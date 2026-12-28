//! Editing commands, their consequences, undo and persistence.

mod common;

use application_core::commands::{End, OpeningType};
use application_core::{Command, ConvertOptions, Progress, Session, convert};
use cad_export::{ExportOptions, Format};
use common::solid_plan;
use document_model::geom::Point;
use document_model::{Document, EntityId, EntityKind, ReferenceKind, Unit, WallAxis};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn session() -> Session {
    let mut s = Session::new();
    let source = s.import("plan.png", solid_plan().png()).expect("import").clone();
    let converted = convert(&source, &ConvertOptions::default(), &Progress::silent()).expect("convert");
    s.set_converted(converted).expect("adopt");
    s
}

fn ids(doc: &Document, kind: &str) -> Vec<EntityId> {
    doc.entities.values().filter(|e| e.kind.type_name() == kind).map(|e| e.id).collect()
}

/// The vertical partition of the test plan.
fn partition(doc: &Document) -> EntityId {
    doc.entities
        .values()
        .find(|e| match e.kind {
            EntityKind::Wall { axis: WallAxis::Line(s), .. } => {
                (s.a.x - 450.0).abs() < 3.0 && (s.b.x - 450.0).abs() < 3.0
            }
            _ => false,
        })
        .map(|e| e.id)
        .expect("partition")
}

fn hosted(doc: &Document, id: EntityId) -> document_model::HostedSpan {
    *doc.entity(id).and_then(|e| e.kind.hosted()).expect("hosted")
}

fn areas(doc: &Document) -> Vec<f64> {
    let mut a: Vec<f64> = doc
        .entities
        .values()
        .filter_map(|e| match &e.kind {
            EntityKind::Room { outline, .. } => Some(outline.area()),
            _ => None,
        })
        .collect();
    a.sort_by(f64::total_cmp);
    a
}

#[test]
fn moving_a_wall_takes_its_door_and_updates_rooms_and_undo_restores_all() {
    let mut s = session();
    let before = s.document().clone();
    let wall = partition(&before);
    let door = ids(&before, "door")[0];
    let room = ids(&before, "room")[0];
    s.execute(&Command::SetLabel { id: room, text: "Office".into() }).expect("label");
    let labelled = s.document().clone();
    s.execute(&Command::Move { ids: vec![wall], dx: 60.0, dy: 0.0 }).expect("move");
    let after = s.document();
    assert!((hosted(after, door).a.x - (hosted(&before, door).a.x + 60.0)).abs() < 1e-9);
    assert_eq!(ids(after, "room").len(), 2);
    assert!(areas(after)[1] > areas(&before)[1] + 20_000.0, "{:?}", areas(after));
    // The room keeps its identity and label.
    assert!(matches!(&after.entity(room).expect("room").kind, EntityKind::Room { label, .. } if label == "Office"));
    assert!(s.undo());
    assert_eq!(s.document(), &labelled);
    assert!(s.redo());
    assert!(areas(s.document())[1] > areas(&before)[1] + 20_000.0);
}

#[test]
fn deleting_a_wall_removes_what_it_hosts() {
    let mut s = session();
    let wall = partition(s.document());
    let before = s.document().clone();
    s.execute(&Command::Delete { ids: vec![wall] }).expect("delete");
    assert!(ids(s.document(), "door").is_empty());
    assert_eq!(ids(s.document(), "room").len(), 1);
    s.undo();
    assert_eq!(s.document(), &before);
}

#[test]
fn split_and_join_keep_openings_on_the_right_piece() {
    let mut s = session();
    let wall = partition(s.document());
    let door = ids(s.document(), "door")[0];
    let walls = ids(s.document(), "wall").len();
    // Splitting inside the door is refused and changes nothing.
    let before = s.document().clone();
    let middle = hosted(&before, door);
    let inside = middle.a.midpoint(middle.b);
    assert!(s.execute(&Command::Split { id: wall, at: inside }).is_err());
    assert_eq!(s.document(), &before);

    let out = s.execute(&Command::Split { id: wall, at: p(450.0, 200.0) }).expect("split");
    let piece = out.created[0];
    assert_eq!(ids(s.document(), "wall").len(), walls + 1);
    let host = hosted(s.document(), door).host.expect("host");
    assert!(host == wall || host == piece);
    s.execute(&Command::Join { a: wall, b: piece }).expect("join");
    assert_eq!(ids(s.document(), "wall").len(), walls);
    assert_eq!(hosted(s.document(), door).host, Some(wall));
}

#[test]
fn openings_are_inserted_resized_retyped_and_validated() {
    let mut s = session();
    let wall = partition(s.document());
    let added = s
        .execute(&Command::InsertOpening { wall, at: p(450.0, 150.0), width: 50.0, kind: OpeningType::Window })
        .expect("insert")
        .created[0];
    assert!((hosted(s.document(), added).width() - 50.0).abs() < 1e-9);
    // Overlap with the existing door and oversize openings are refused.
    let door = ids(s.document(), "door")[0];
    let on_door = hosted(s.document(), door);
    for command in [
        Command::InsertOpening { wall, at: on_door.a.midpoint(on_door.b), width: 40.0, kind: OpeningType::Door },
        Command::SetOpeningWidth { id: added, width: 10_000.0 },
        Command::SetThickness { ids: vec![wall], thickness: -1.0 },
        Command::AddWall { a: p(0.0, 0.0), b: p(f64::NAN, 0.0), thickness: 10.0 },
    ] {
        assert!(s.execute(&command).is_err(), "{command:?}");
    }
    s.execute(&Command::SetOpeningType { id: added, kind: OpeningType::Door }).expect("retype");
    assert_eq!(ids(s.document(), "door").len(), 2);
    assert_eq!(s.document().entity(added).expect("entity").layer, "A-DOOR");
}

#[test]
fn end_point_editing_drags_joined_walls() {
    let mut s = session();
    let top =
        s.execute(&Command::AddWall { a: p(2000.0, 0.0), b: p(2200.0, 0.0), thickness: 10.0 }).expect("wall").created
            [0];
    let side = s
        .execute(&Command::AddWall { a: p(2200.0, 0.0), b: p(2200.0, 100.0), thickness: 10.0 })
        .expect("wall")
        .created[0];
    s.execute(&Command::SetEndpoint { id: top, end: End::B, point: p(2250.0, 0.0), keep_joined: true })
        .expect("drag");
    let Some(EntityKind::Wall { axis, .. }) = s.document().entity(side).map(|e| &e.kind) else { panic!() };
    assert_eq!(axis.start(), p(2250.0, 0.0));
    // Extend then trim a line against a wall.
    let line = s.execute(&Command::AddLine { a: p(2100.0, 20.0), b: p(2100.0, 60.0) }).expect("line").created[0];
    s.execute(&Command::Extend { id: line, target: top }).expect("extend");
    s.execute(&Command::AddWall { a: p(2000.0, 40.0), b: p(2180.0, 40.0), thickness: 4.0 }).expect("cutter");
    let cutter = *ids(s.document(), "wall").last().expect("cutter");
    s.execute(&Command::Trim { id: line, cutter, pick: p(2100.0, 55.0) }).expect("trim");
    let Some(EntityKind::Line { a, b }) = s.document().entity(line).map(|e| e.kind.clone()) else { panic!() };
    assert_eq!((a.y.min(b.y), a.y.max(b.y)), (0.0, 40.0));
}

#[test]
fn calibration_sets_real_units_and_locked_layers_are_protected() {
    let mut s = session();
    assert!(s.view().expect("view").mm_per_unit.is_none());
    s.execute(&Command::Calibrate {
        p1: p(100.0, 100.0),
        p2: p(800.0, 100.0),
        distance: 7.0,
        unit: Unit::M,
        replace: true,
        kind: ReferenceKind::Distance,
    })
    .expect("calibrate");
    assert!((s.view().expect("view").mm_per_unit.expect("scale") - 10.0).abs() < 1e-9);
    let wall = partition(s.document());
    s.execute(&Command::SetLayerState { layer: "A-WALL".into(), visible: true, locked: true }).expect("lock");
    assert!(s.execute(&Command::Delete { ids: vec![wall] }).is_err());
    assert!(s.document().entity(wall).is_some());
}

#[test]
fn a_saved_project_reopens_identically() {
    let mut s = session();
    let wall = partition(s.document());
    s.execute(&Command::Move { ids: vec![wall], dx: 10.0, dy: 0.0 }).expect("move");
    assert!(s.is_dirty());
    let bytes = project_format::encode(&s.project().expect("project")).expect("encode");
    s.mark_saved();
    assert!(!s.is_dirty());

    let mut reopened = Session::new();
    reopened.open(project_format::decode(&bytes).expect("decode"), true).expect("open");
    assert_eq!(reopened.document(), s.document());
    assert_eq!(reopened.working_image(), s.working_image());
    assert_eq!(reopened.source().expect("source").bytes, s.source().expect("source").bytes);
    assert!(!reopened.is_dirty());
}

#[test]
fn the_view_and_the_export_come_from_the_same_geometry() {
    let s = session();
    let view = s.view().expect("view");
    assert_eq!(view.entities.len(), s.document().entities.len());
    assert!(!view.wall_bodies.is_empty());
    let dxf = s.export(Format::Dxf, &ExportOptions::default()).expect("export");
    assert!(dxf.bytes.starts_with(b"  0\nSECTION") || dxf.bytes.starts_with(b"0\nSECTION"));
}
