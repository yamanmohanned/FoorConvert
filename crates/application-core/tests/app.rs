//! The request dispatcher used by the desktop shell.

mod common;

use application_core::{App, Reply};
use common::solid_plan;
use serde_json::{Value, json};

fn call(app: &App, op: &str, args: Value) -> Result<Value, String> {
    match app.dispatch(op, &args, Vec::new())? {
        Reply::Json(v) => Ok(v),
        Reply::Bytes(b) => Ok(json!({ "bytes": b.len() })),
    }
}

fn open(dir: &std::path::Path) -> App {
    let app = App::new(dir);
    app.dispatch("import", &json!({ "name": "plan.png" }), solid_plan().png()).expect("import");
    call(&app, "convert", json!({})).expect("convert");
    app
}

#[test]
fn import_convert_edit_export_save_and_reopen() {
    let dir = tempfile::tempdir().expect("tempdir");
    let app = open(dir.path());
    let state = call(&app, "state", json!({})).expect("state");
    assert_eq!(state["license"]["edition"], "trial");
    assert_eq!(state["document"]["dirty"], true);
    let edit = json!({ "command": { "type": "add_line", "a": { "x": 1, "y": 1 }, "b": { "x": 50, "y": 1 } } });
    let reply = call(&app, "execute", edit).expect("execute");
    assert_eq!(reply["outcome"]["created"].as_array().map(Vec::len), Some(1));
    for format in ["dxf", "svg", "pdf", "png", "json", "csv"] {
        let out = call(&app, "export", json!({ "format": format })).expect(format);
        assert!(out["bytes"].as_u64().is_some_and(|n| n > 50), "{format}");
    }
    let Reply::Bytes(project) = app.dispatch("project_bytes", &Value::Null, Vec::new()).expect("save") else {
        panic!("bytes expected")
    };
    let image = |app: &App| {
        let Reply::Bytes(png) = app.dispatch("working_image", &Value::Null, Vec::new()).expect("image") else {
            panic!("bytes expected")
        };
        png
    };
    let before = image(&app);
    let again = App::new(dir.path());
    let Reply::Json(state) = again.dispatch("open_project", &Value::Null, project).expect("open") else {
        panic!("state expected")
    };
    assert_eq!(image(&again), before);
    assert_eq!(state["document"]["entities"], reply["document"]["entities"]);
    assert_eq!(state["document"]["dirty"], false);
}

#[test]
fn unsaved_work_is_offered_for_recovery() {
    let dir = tempfile::tempdir().expect("tempdir");
    {
        let app = open(dir.path());
        assert_eq!(call(&app, "autosave", json!({})).expect("autosave")["written"], true);
        // The application ends here without saving.
    }
    let next = App::new(dir.path());
    let store = project_format::Autosaves::new(dir.path().join("recovery"));
    let found = next.recoveries();
    assert_eq!(found.len(), 1);
    let state = call(&next, "recover", json!({ "id": found[0].id })).expect("recover");
    assert_eq!(state["document"]["dirty"], true);
    assert_eq!(store.list().len(), 1, "the work stays protected until it is saved");
}

#[test]
fn an_ended_evaluation_blocks_export_but_not_work() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("first-run"), "1000").expect("old trial");
    let app = open(dir.path());
    let err = call(&app, "export", json!({ "format": "dxf" })).expect_err("blocked");
    assert!(err.contains("evaluation"), "{err}");
    assert!(app.dispatch("project_bytes", &Value::Null, Vec::new()).is_ok());
    assert!(call(&app, "activate", json!({ "token": "FCL1.x.y" })).is_err());
}

#[test]
fn bad_requests_are_errors_not_crashes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let app = App::new(dir.path());
    for (op, args) in [
        ("nope", json!({})),
        ("convert", json!({})),
        ("execute", json!({ "command": { "type": "delete", "ids": [1] } })),
        ("export", json!({ "format": "dwg" })),
        ("recover", json!({ "id": "../../etc/passwd" })),
    ] {
        assert!(call(&app, op, args).is_err(), "{op}");
    }
    assert!(app.dispatch("import", &json!({ "name": "x.exe" }), b"MZ\x90\x00".to_vec()).is_err());
}

#[test]
fn saved_and_opened_projects_are_listed_as_recent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let app = open(dir.path());
    let path = dir.path().join("house.fcproj");
    assert!(!app.is_recent(&path));
    let state = app.save_to(&path).expect("save");
    assert_eq!(state["recent"][0]["name"], "house");
    let again = App::new(dir.path());
    assert!(again.is_recent(&path));
    again.open_from(&path).expect("open");
    let state = call(&again, "state", json!({})).expect("state");
    assert_eq!(state["recent"].as_array().map(Vec::len), Some(1));
    // Deleted files drop off the list.
    std::fs::remove_file(&path).expect("delete");
    assert!(!again.is_recent(&path));
}
