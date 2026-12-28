// Release builds on Windows have no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! The desktop shell: a thin layer between the interface and the application
//! core. All file access happens here, only for files the user chose.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use application_core::{App, Reply};
use serde_json::{Value, json};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager, State, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

const PLAN_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "pdf"];
const MAX_FILE: u64 = 300 * 1024 * 1024;

struct Shell {
    core: Arc<App>,
    /// The file the open project was last saved to or opened from.
    project: Mutex<Option<PathBuf>>,
}

impl Shell {
    fn set_project(&self, path: Option<PathBuf>) {
        *self.project.lock().unwrap_or_else(PoisonError::into_inner) = path;
    }

    fn project(&self) -> Option<PathBuf> {
        self.project.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// Run core work off the interface thread.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

async fn dispatch(shell: &Shell, op: String, args: Value) -> Result<Reply, String> {
    let core = Arc::clone(&shell.core);
    // These replace the document, so it no longer belongs to the saved file.
    if op == "recover" {
        shell.set_project(None);
    }
    blocking(move || core.dispatch(&op, &args, Vec::new())).await
}

#[tauri::command]
async fn api(shell: State<'_, Shell>, op: String, args: Value) -> Result<Value, String> {
    match dispatch(&shell, op, args).await? {
        Reply::Json(v) => Ok(v),
        Reply::Bytes(_) => Err("this operation returns bytes".into()),
    }
}

#[tauri::command]
async fn api_bytes(shell: State<'_, Shell>, op: String, args: Value) -> Result<Response, String> {
    match dispatch(&shell, op, args).await? {
        Reply::Bytes(b) => Ok(Response::new(b)),
        Reply::Json(_) => Err("this operation does not return bytes".into()),
    }
}

fn read_limited(path: &Path) -> Result<Vec<u8>, String> {
    let size = fs::metadata(path).map_err(|e| format!("cannot open the file: {e}"))?.len();
    if size > MAX_FILE {
        return Err("the file is larger than 300 MB".into());
    }
    fs::read(path).map_err(|e| format!("cannot read the file: {e}"))
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| "plan".into(), |n| n.to_string_lossy().into_owned())
}

fn percent_decode(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

/// Dropped or pasted files arrive as raw bytes.
#[tauri::command]
async fn import_file(shell: State<'_, Shell>, request: Request<'_>) -> Result<Value, String> {
    let InvokeBody::Raw(bytes) = request.body() else { return Err("expected file contents".into()) };
    let name = request
        .headers()
        .get("x-file-name")
        .and_then(|v| v.to_str().ok())
        .and_then(percent_decode)
        .ok_or("missing file name")?;
    let bytes = bytes.clone();
    let core = Arc::clone(&shell.core);
    let state = blocking(move || core.import(&name, bytes)).await?;
    shell.set_project(None);
    Ok(state)
}

#[tauri::command]
async fn pick_import(app: AppHandle, shell: State<'_, Shell>) -> Result<Option<Value>, String> {
    let dialog = app.dialog().file().add_filter("Floor plans", PLAN_EXTENSIONS);
    let Some(picked) = dialog.blocking_pick_file() else { return Ok(None) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let core = Arc::clone(&shell.core);
    let state = blocking(move || core.import(&file_name(&path), read_limited(&path)?)).await?;
    shell.set_project(None);
    Ok(Some(state))
}

#[tauri::command]
async fn open_project(app: AppHandle, shell: State<'_, Shell>) -> Result<Option<Value>, String> {
    let dialog = app.dialog().file().add_filter("FloorConvert projects", &["fcproj"]);
    let Some(picked) = dialog.blocking_pick_file() else { return Ok(None) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let core = Arc::clone(&shell.core);
    let from = path.clone();
    let state = blocking(move || core.open_from(&from)).await?;
    // A recovered backup must not overwrite the damaged original unasked.
    shell.set_project(state["recovered_from_backup"].is_null().then_some(path));
    Ok(Some(state))
}

/// Open a project from the recent list. Other paths are refused.
#[tauri::command]
async fn open_recent(shell: State<'_, Shell>, path: String) -> Result<Value, String> {
    let path = PathBuf::from(path);
    if !shell.core.is_recent(&path) {
        return Err("that project is no longer in the recent list".into());
    }
    let core = Arc::clone(&shell.core);
    let from = path.clone();
    let state = blocking(move || core.open_from(&from)).await?;
    shell.set_project(state["recovered_from_backup"].is_null().then_some(path));
    Ok(state)
}

#[tauri::command]
async fn save_project(app: AppHandle, shell: State<'_, Shell>, save_as: bool) -> Result<Option<Value>, String> {
    let path = match shell.project().filter(|_| !save_as) {
        Some(path) => path,
        None => {
            let name = shell.core.session().view().map(|v| v.name).ok_or("there is nothing to save yet")?;
            let dialog = app
                .dialog()
                .file()
                .add_filter("FloorConvert projects", &["fcproj"])
                .set_file_name(format!("{name}.fcproj"));
            let Some(picked) = dialog.blocking_save_file() else { return Ok(None) };
            picked.into_path().map_err(|e| e.to_string())?
        }
    };
    let core = Arc::clone(&shell.core);
    let to = path.clone();
    let state = blocking(move || core.save_to(&to)).await?;
    shell.set_project(Some(path));
    Ok(Some(state))
}

#[tauri::command]
async fn export_file(
    app: AppHandle,
    shell: State<'_, Shell>,
    format: String,
    options: Value,
) -> Result<Option<String>, String> {
    if !matches!(format.as_str(), "dxf" | "svg" | "pdf" | "png" | "json" | "csv") {
        return Err("unsupported export format".into());
    }
    // Build the file first: licensing and content errors come before a dialog.
    let core = Arc::clone(&shell.core);
    let args = json!({ "format": format, "options": options });
    let Reply::Bytes(bytes) = blocking(move || core.dispatch("export", &args, Vec::new())).await? else {
        return Err("export produced no file".into());
    };
    let name = shell.core.session().view().map_or_else(|| "floor-plan".into(), |v| v.name);
    let dialog = app
        .dialog()
        .file()
        .add_filter(format.to_uppercase(), &[format.as_str()])
        .set_file_name(format!("{name}.{format}"));
    let Some(picked) = dialog.blocking_save_file() else { return Ok(None) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let shown = file_name(&path);
    blocking(move || project_format::write_atomic(&path, &bytes).map_err(|e| e.to_string())).await?;
    Ok(Some(shown))
}

/// A file passed on the command line, for example by double-clicking a project.
fn open_argument(shell: &Shell) {
    let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) else { return };
    let extension = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let result = if extension == "fcproj" {
        shell.core.open_from(&path).map(|state| {
            if state["recovered_from_backup"].is_null() {
                shell.set_project(Some(path.clone()));
            }
        })
    } else if PLAN_EXTENSIONS.contains(&extension.as_str()) {
        read_limited(&path).and_then(|bytes| shell.core.import(&file_name(&path), bytes)).map(|_| ())
    } else {
        return;
    };
    if let Err(e) = result {
        eprintln!("could not open the file given at start: {e}");
    }
}

/// Keep a note of crashes. It holds the location in the program, never file
/// contents or names.
fn record_panics(directory: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info.location().map(ToString::to_string).unwrap_or_default();
        let _ = fs::create_dir_all(&directory).and_then(|()| {
            fs::write(directory.join("last-crash.txt"), format!("{}\n{location}\n", application_core::APP_VERSION))
        });
        previous(info);
    }));
}

fn main() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            record_panics(data.clone());
            let shell = Shell { core: Arc::new(App::new(data)), project: Mutex::new(None) };
            open_argument(&shell);
            app.manage(shell);
            Ok(())
        })
        .on_window_event(|window, event| {
            let WindowEvent::CloseRequested { api, .. } = event else { return };
            let shell = window.state::<Shell>();
            if !shell.core.is_dirty() {
                return;
            }
            api.prevent_close();
            let core = Arc::clone(&shell.core);
            let target = window.clone();
            window
                .dialog()
                .message("There are unsaved changes. A recovery copy will be kept if you quit now.")
                .title("Quit FloorConvert?")
                .buttons(MessageDialogButtons::OkCancelCustom("Quit".into(), "Keep working".into()))
                .show(move |quit| {
                    if quit {
                        let _ = core.autosave();
                        let _ = target.destroy();
                    }
                });
        })
        .invoke_handler(tauri::generate_handler![
            api,
            api_bytes,
            import_file,
            pick_import,
            open_project,
            open_recent,
            save_project,
            export_file
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        eprintln!("FloorConvert could not start: {e}");
        std::process::exit(1);
    }
}
