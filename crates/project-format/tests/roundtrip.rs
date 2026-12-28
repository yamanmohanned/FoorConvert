use std::fs;
use std::io::{Cursor, Write};

use document_model::geom::{Arc, Point, Segment};
use document_model::{Document, EntityKind, Method, Provenance, WallAxis};
use project_format::{Autosaves, Project, ProjectError, SourceFile, backup_path, decode, encode, load, save};

fn project() -> Project {
    let mut document = Document { name: "House".into(), ..Default::default() };
    let provenance = Provenance { method: Method::RasterCv, source_region: None };
    let wall = EntityKind::Wall {
        axis: WallAxis::Line(Segment::new(Point::new(0.1 + 0.2, 1.0 / 3.0), Point::new(1_234.567_890_123, 2e-7))),
        thickness: 19.999_999_999_9,
    };
    document.push(wall, provenance.clone(), Some(0.87));
    let arc = EntityKind::Arc { arc: Arc::new(Point::new(5.5, -3.25), 100.0 / 7.0, 0.1, 2.0 / 3.0) };
    document.push(arc, provenance, None);
    Project {
        document,
        source: Some(SourceFile { file_name: "plan.png".into(), bytes: (0..=255).cycle().take(5000).collect() }),
        app_version: "0.1.0".into(),
        created: 1_700_000_000,
        modified: 1_700_000_100,
    }
}

#[test]
fn saving_and_opening_never_drifts() {
    let original = project();
    let mut current = original.clone();
    for _ in 0..5 {
        current = decode(&encode(&current).expect("encode")).expect("decode");
    }
    assert_eq!(current, original);
}

#[test]
fn a_damaged_file_falls_back_to_the_backup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("house.fcproj");
    let mut p = project();
    save(&path, &p).expect("first save");
    p.document.name = "House v2".into();
    save(&path, &p).expect("second save");
    assert!(backup_path(&path).exists());
    assert_eq!(load(&path).expect("load").project.document.name, "House v2");

    fs::write(&path, b"power failed here").expect("damage");
    let loaded = load(&path).expect("recover");
    assert_eq!(loaded.project.document.name, "House");
    assert!(loaded.recovered_from_backup.is_some());

    // Saving over the damaged file must keep the good backup.
    save(&path, &p).expect("save again");
    assert_eq!(decode(&fs::read(backup_path(&path)).expect("read")).expect("backup").document.name, "House");
}

#[test]
fn corruption_is_detected() {
    let bytes = encode(&project()).expect("encode");
    for cut in [0, 10, bytes.len() / 2, bytes.len() - 5] {
        assert!(decode(&bytes[..cut]).is_err(), "truncated at {cut}");
    }
    let mut flipped = 0;
    for i in (40..bytes.len() - 40).step_by(97) {
        let mut bad = bytes.clone();
        bad[i] ^= 0x55;
        // A flipped byte is either rejected or lies in unused ZIP metadata.
        match decode(&bad) {
            Ok(p) => assert_eq!(p.document, project().document, "silent change at byte {i}"),
            Err(_) => flipped += 1,
        }
    }
    assert!(flipped > 0);
}

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).expect("start");
        zip.write_all(data).expect("write");
    }
    zip.finish().expect("finish").into_inner()
}

#[test]
fn hostile_archives_are_rejected() {
    let manifest = |version: u32, path: &str| {
        format!(
            r#"{{"format":"floorconvert-project","format_version":{version},"schema_version":1,
               "app_version":"0","created":0,"modified":0,
               "entries":[{{"path":"{path}","size":1,"sha256":"00"}}]}}"#
        )
    };
    let traversal = archive(&[("manifest.json", manifest(1, "source/../../etc/passwd").as_bytes())]);
    assert!(matches!(decode(&traversal), Err(ProjectError::Damaged(_))));
    let newer = archive(&[("manifest.json", manifest(99, "document.json").as_bytes())]);
    assert!(matches!(decode(&newer), Err(ProjectError::Newer(99))));
    let other = archive(&[("hello.txt", b"hi")]);
    assert!(matches!(decode(&other), Err(ProjectError::NotAProject)));
}

#[test]
fn autosaves_are_listed_and_discarded() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Autosaves::new(dir.path().join("recovery"));
    assert!(store.list().is_empty());
    store.write("session-1", &project()).expect("write");
    fs::write(dir.path().join("recovery/junk.autosave"), b"junk").expect("junk");
    let found = store.list();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "House");
    assert!(store.write("../escape", &project()).is_err());
    store.discard("session-1").expect("discard");
    store.discard("session-1").expect("discard twice");
    assert!(store.list().is_empty());
}
