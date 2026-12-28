//! Random editing sessions: whatever the commands, the document stays
//! consistent, a refused command changes nothing, and undo and persistence are
//! exact.

mod common;

use std::sync::OnceLock;

use application_core::commands::{End, OpeningType, run};
use application_core::{Command, ConvertOptions, Progress, SourceAsset, convert};
use common::solid_plan;
use document_model::geom::Point;
use document_model::{Document, Editor, EntityId, EntityKind, ReviewState};
use proptest::prelude::*;

fn original() -> &'static Document {
    static DOC: OnceLock<Document> = OnceLock::new();
    DOC.get_or_init(|| {
        let source = SourceAsset::new("plan.png", solid_plan().png()).expect("source");
        convert(&source, &ConvertOptions::default(), &Progress::silent()).expect("convert").document
    })
}

/// A command whose targets are chosen by index into whatever exists.
#[derive(Clone, Debug)]
struct Step {
    op: u8,
    first: usize,
    second: usize,
    x: f64,
    y: f64,
}

fn step() -> impl Strategy<Value = Step> {
    (0u8..16, 0usize..64, 0usize..64, -50.0..900.0f64, -50.0..700.0f64).prop_map(|(op, first, second, x, y)| Step {
        op,
        first,
        second,
        x,
        y,
    })
}

fn command(doc: &Document, s: &Step) -> Option<Command> {
    let ids: Vec<EntityId> = doc.entities.keys().copied().collect();
    let pick = |i: usize| ids.get(i % ids.len().max(1)).copied();
    let (id, other) = (pick(s.first)?, pick(s.second)?);
    let at = Point::new(s.x, s.y);
    let near = Point::new(s.x + 40.0 + s.second as f64, s.y);
    Some(match s.op {
        0 => Command::AddWall { a: at, b: near, thickness: 12.0 },
        1 => Command::AddLine { a: at, b: near },
        2 => Command::InsertOpening { wall: id, at, width: 20.0 + s.second as f64, kind: OpeningType::Door },
        3 => Command::Move { ids: vec![id, other], dx: s.x / 20.0, dy: s.y / 20.0 },
        4 => Command::Rotate { ids: vec![id], center: at, degrees: s.x },
        5 => Command::Delete { ids: vec![id] },
        6 => Command::Split { id, at },
        7 => Command::Join { a: id, b: other },
        8 => Command::Trim { id, cutter: other, pick: at },
        9 => Command::Extend { id, target: other },
        10 => Command::SetEndpoint { id, end: End::A, point: at, keep_joined: s.second % 2 == 0 },
        11 => Command::SetThickness { ids: vec![id], thickness: 1.0 + s.second as f64 },
        12 => Command::SetOpeningWidth { id, width: 5.0 + s.x.abs() / 4.0 },
        13 => Command::SetOpeningType { id, kind: OpeningType::Window },
        14 => Command::LinesToWalls { ids: vec![id], thickness: 8.0 },
        _ => Command::SetReview { ids: vec![id], state: ReviewState::Rejected },
    })
}

fn finite(p: Point) -> bool {
    p.is_finite()
}

fn check(doc: &Document) -> Result<(), TestCaseError> {
    for e in doc.entities.values() {
        prop_assert!(e.id.0 < doc.next_id);
        let b = e.kind.bbox();
        prop_assert!(b.is_empty() || (finite(b.min) && finite(b.max)), "non-finite geometry in {e:?}");
        if let Some(span) = e.kind.hosted()
            && let Some(host) = span.host
        {
            let wall = doc.entity(host).map(|w| &w.kind);
            let Some(EntityKind::Wall { axis, .. }) = wall else {
                return Err(TestCaseError::fail(format!("opening {} lost its wall", e.id.0)));
            };
            prop_assert!(axis.distance_to(span.a) < 1e-6 && axis.distance_to(span.b) < 1e-6, "opening off its wall");
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn random_edits_stay_consistent_and_fully_undoable(steps in prop::collection::vec(step(), 1..40)) {
        let mut editor = Editor::new(original().clone());
        let mut applied = 0;
        for s in &steps {
            let Some(cmd) = command(editor.doc(), s) else { continue };
            let before = editor.doc().clone();
            match run(&mut editor, &cmd) {
                Ok(_) => applied += usize::from(editor.doc() != &before),
                Err(_) => prop_assert_eq!(editor.doc(), &before, "a refused command changed the document: {:?}", cmd),
            }
            check(editor.doc())?;
        }
        let edited = editor.doc().clone();

        // Stored and read back without drift.
        let text = serde_json::to_string(&edited).expect("serialise");
        prop_assert_eq!(&serde_json::from_str::<Document>(&text).expect("parse"), &edited);

        let mut undone = 0;
        while editor.undo() {
            undone += 1;
            check(editor.doc())?;
        }
        prop_assert!(undone >= applied);
        prop_assert_eq!(&editor.doc().entities, &original().entities);
        prop_assert_eq!(&editor.doc().layers, &original().layers);
        while editor.redo() {}
        prop_assert_eq!(&editor.doc().entities, &edited.entities);
    }
}
