//! The application service used by every front end. One request dispatcher
//! serves the desktop shell and the development harness, so both exercise the
//! same behaviour.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use cad_export::{ExportOptions, Format, build_drawing};
use document_model::PreprocessParams;
use licensing::{Status, VerifyingKey, verify};
use project_format::{Autosaves, Recovery};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::Command;
use crate::pipeline::{ConvertOptions, Progress, convert};
use crate::session::{Session, now};
use crate::source::SourceAsset;

pub enum Reply {
    Json(Value),
    Bytes(Vec<u8>),
}

#[derive(Serialize)]
struct SourceSummary<'a> {
    file_name: &'a str,
    format: document_model::SourceFormat,
    size: usize,
    pages: &'a [pdf_import::PageInfo],
}

#[derive(Clone, Default, Serialize)]
pub struct ConversionProgress {
    pub running: bool,
    pub stage: String,
    pub fraction: f64,
}

pub struct App {
    session: Mutex<Session>,
    progress: Mutex<ConversionProgress>,
    cancel: AtomicBool,
    data_dir: PathBuf,
    autosaves: Autosaves,
    /// Identifies this run's recovery file.
    recovery_id: String,
    license_key: Option<VerifyingKey>,
}

/// A panic while holding a lock leaves the last consistent document; keep
/// serving it so that the user can still save.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|e| format!("invalid '{name}': {e}"))
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Deserialize)]
struct PreviewArgs {
    #[serde(default)]
    page: u32,
    #[serde(default = "default_dpi")]
    dpi: f64,
    #[serde(default)]
    preprocess: PreprocessParams,
}

fn default_dpi() -> f64 {
    pdf_import::DEFAULT_DPI
}

impl App {
    /// `data_dir` holds the evaluation start date, the license and recovery
    /// files.
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        let data_dir = data_dir.into();
        let autosaves = Autosaves::new(data_dir.join("recovery"));
        // Unique per run even when a process id is reused at once.
        let started = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let recovery_id = format!("{started}-{}", std::process::id());
        Self {
            session: Mutex::new(Session::new()),
            progress: Mutex::default(),
            cancel: AtomicBool::new(false),
            data_dir,
            autosaves,
            recovery_id,
            license_key: licensing::build_key(),
        }
    }

    fn license_path(&self) -> PathBuf {
        self.data_dir.join("license.fcl")
    }

    fn trial_started(&self) -> u64 {
        let path = self.data_dir.join("first-run");
        if let Some(t) = fs::read_to_string(&path).ok().and_then(|s| s.trim().parse().ok()) {
            return t;
        }
        let t = now();
        let _ = fs::create_dir_all(&self.data_dir).and_then(|()| fs::write(path, t.to_string()));
        t
    }

    pub fn license(&self) -> Status {
        let token = fs::read_to_string(self.license_path()).ok();
        licensing::status(token.as_deref(), self.license_key.as_ref(), self.trial_started(), now())
    }

    pub fn session(&self) -> MutexGuard<'_, Session> {
        lock(&self.session)
    }

    pub fn is_dirty(&self) -> bool {
        self.session().is_dirty()
    }

    fn state(&self) -> Value {
        let session = self.session();
        let source = session.source().map(|s| SourceSummary {
            file_name: &s.file_name,
            format: s.format,
            size: s.bytes.len(),
            pages: &s.pages,
        });
        json!({
            "source": source,
            "document": session.view(),
            "license": self.license(),
            "recent": crate::recent::list(&self.data_dir),
            "version": crate::APP_VERSION,
        })
    }

    pub fn import(&self, name: &str, bytes: Vec<u8>) -> Result<Value, String> {
        if self.progress().running {
            return Err("wait for the running conversion to finish or cancel it".into());
        }
        self.session().import(name, bytes).map_err(text)?;
        self.discard_own_recovery();
        Ok(self.state())
    }

    pub fn progress(&self) -> ConversionProgress {
        lock(&self.progress).clone()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Runs on the calling thread without holding the session, so that the
    /// interface can keep reading state, poll progress and cancel.
    pub fn convert(&self, options: &ConvertOptions) -> Result<Value, String> {
        let source: SourceAsset = self.session().source().cloned().ok_or("import a floor plan first")?;
        {
            let mut p = lock(&self.progress);
            if p.running {
                return Err("a conversion is already running".into());
            }
            *p = ConversionProgress { running: true, stage: "Starting".into(), fraction: 0.0 };
        }
        self.cancel.store(false, Ordering::SeqCst);
        let report = |stage: &str, fraction: f64| {
            *lock(&self.progress) = ConversionProgress { running: true, stage: stage.into(), fraction };
        };
        let cancelled = || self.cancel.load(Ordering::SeqCst);
        // A defect in a parser or in recognition must not take the app down.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            convert(&source, options, &Progress { report: &report, cancelled: &cancelled })
        }));
        *lock(&self.progress) = ConversionProgress::default();
        let converted =
            result.map_err(|_| "the conversion failed unexpectedly on this file".to_string())?.map_err(text)?;
        {
            let mut session = self.session();
            if session.source().map(|s| &s.sha256) != Some(&source.sha256) {
                return Err("another file was imported during the conversion".into());
            }
            session.set_converted(converted).map_err(text)?;
        }
        Ok(self.state())
    }

    fn execute(&self, command: &Command) -> Result<Value, String> {
        let mut session = self.session();
        let outcome = session.execute(command).map_err(text)?;
        Ok(json!({ "outcome": outcome, "document": session.view() }))
    }

    fn export(&self, format: Format, options: &ExportOptions) -> Result<Vec<u8>, String> {
        if !self.license().entitlements.export {
            return Err("The evaluation period has ended. Activate a license to export; your projects can \
                        still be opened, edited and saved."
                .into());
        }
        Ok(self.session().export(format, options).map_err(text)?.bytes)
    }

    fn export_report(&self, options: &ExportOptions) -> Result<Value, String> {
        let session = self.session();
        if !session.has_document() {
            return Err("there is nothing to export yet".into());
        }
        let (_, report) = build_drawing(session.document(), options);
        serde_json::to_value(report).map_err(text)
    }

    fn project_bytes(&self) -> Result<Vec<u8>, String> {
        let project = self.session().project().map_err(text)?;
        project_format::encode(&project).map_err(text)
    }

    fn mark_saved(&self) {
        self.session().mark_saved();
        self.discard_own_recovery();
    }

    fn discard_own_recovery(&self) {
        let _ = self.autosaves.discard(&self.recovery_id);
    }

    /// Save to a file chosen by the user in a native dialog.
    pub fn save_to(&self, path: &Path) -> Result<Value, String> {
        let project = self.session().project().map_err(text)?;
        project_format::save(path, &project).map_err(text)?;
        self.mark_saved();
        crate::recent::remember(&self.data_dir, path, now());
        Ok(self.state())
    }

    pub fn open_from(&self, path: &Path) -> Result<Value, String> {
        let loaded = project_format::load(path).map_err(text)?;
        let backup = loaded.recovered_from_backup;
        self.session().open(loaded.project, backup.is_none()).map_err(text)?;
        self.discard_own_recovery();
        crate::recent::remember(&self.data_dir, path, now());
        let mut state = self.state();
        state["recovered_from_backup"] = json!(backup);
        Ok(state)
    }

    /// Whether `path` is on the recent list, which is the only way the
    /// interface may name a file to open.
    pub fn is_recent(&self, path: &Path) -> bool {
        crate::recent::list(&self.data_dir).iter().any(|r| Path::new(&r.path) == path)
    }

    fn open_bytes(&self, bytes: &[u8]) -> Result<Value, String> {
        let project = project_format::decode(bytes).map_err(text)?;
        self.session().open(project, true).map_err(text)?;
        self.discard_own_recovery();
        Ok(self.state())
    }

    /// Write unsaved work to the recovery folder. Returns whether it did.
    pub fn autosave(&self) -> Result<bool, String> {
        let project = {
            let session = self.session();
            if !session.is_dirty() {
                return Ok(false);
            }
            session.project().map_err(text)?
        };
        self.autosaves.write(&self.recovery_id, &project).map_err(text)?;
        Ok(true)
    }

    /// Unsaved work left behind by earlier runs.
    pub fn recoveries(&self) -> Vec<Recovery> {
        self.autosaves.list().into_iter().filter(|r| r.id != self.recovery_id).collect()
    }

    fn recover(&self, id: &str) -> Result<Value, String> {
        let project = self.autosaves.read(id).map_err(text)?;
        self.session().open(project, false).map_err(text)?;
        // Keep a copy under this run's id before dropping the old file.
        self.autosave()?;
        if id != self.recovery_id {
            self.autosaves.discard(id).map_err(text)?;
        }
        Ok(self.state())
    }

    fn activate(&self, token: &str) -> Result<Value, String> {
        verify(token, self.license_key.as_ref(), now()).map_err(text)?;
        fs::create_dir_all(&self.data_dir).map_err(text)?;
        project_format::write_atomic(&self.license_path(), token.trim().as_bytes()).map_err(text)?;
        Ok(self.state())
    }

    /// Handle one request. `payload` carries file contents.
    pub fn dispatch(&self, op: &str, args: &Value, payload: Vec<u8>) -> Result<Reply, String> {
        let json = |v: Value| Ok(Reply::Json(v));
        match op {
            "state" => json(self.state()),
            "import" => json(self.import(&arg::<String>(args, "name")?, payload)?),
            "preview" => {
                let a: PreviewArgs = serde_json::from_value(args.clone()).map_err(text)?;
                Ok(Reply::Bytes(self.session().preview(a.page, a.dpi, &a.preprocess).map_err(text)?))
            }
            "convert" => {
                let options: Option<ConvertOptions> = arg(args, "options")?;
                json(self.convert(&options.unwrap_or_default())?)
            }
            "progress" => json(serde_json::to_value(self.progress()).map_err(text)?),
            "cancel" => {
                self.cancel();
                json(Value::Null)
            }
            "execute" => json(self.execute(&arg(args, "command")?)?),
            "undo" => {
                self.session().undo();
                json(self.state())
            }
            "redo" => {
                self.session().redo();
                json(self.state())
            }
            "working_image" => {
                Ok(Reply::Bytes(self.session().working_image().ok_or("there is no image to show")?.to_vec()))
            }
            "export_report" => {
                let options: Option<ExportOptions> = arg(args, "options")?;
                json(self.export_report(&options.unwrap_or_default())?)
            }
            "export" => {
                let options: Option<ExportOptions> = arg(args, "options")?;
                Ok(Reply::Bytes(self.export(arg(args, "format")?, &options.unwrap_or_default())?))
            }
            "project_bytes" => Ok(Reply::Bytes(self.project_bytes()?)),
            "mark_saved" => {
                self.mark_saved();
                json(self.state())
            }
            "open_project" => json(self.open_bytes(&payload)?),
            "autosave" => json(json!({ "written": self.autosave()? })),
            "recoveries" => json(json!(
                self.recoveries()
                    .into_iter()
                    .map(|r| json!({ "id": r.id, "name": r.name, "modified": r.modified }))
                    .collect::<Vec<_>>()
            )),
            "recover" => json(self.recover(&arg::<String>(args, "id")?)?),
            "discard_recovery" => {
                self.autosaves.discard(&arg::<String>(args, "id")?).map_err(text)?;
                json(Value::Null)
            }
            "activate" => json(self.activate(&arg::<String>(args, "token")?)?),
            other => Err(format!("unknown operation '{other}'")),
        }
    }
}
