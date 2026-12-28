//! The `.fcproj` project file: a ZIP container holding a manifest with
//! checksums, the geometry document and the untouched original source.
//!
//! ```text
//! manifest.json   format, versions, timestamps, entry checksums
//! document.json   the authoritative geometry and review state
//! source/<name>   the imported file, byte for byte
//! ```
//!
//! Writing is atomic (temporary file, flush, rename) and keeps the previous
//! version as `<name>.fcproj.bak`.

mod autosave;

use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};

use document_model::{Document, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub use autosave::{Autosaves, Recovery};

pub const EXTENSION: &str = "fcproj";
const FORMAT: &str = "floorconvert-project";
const FORMAT_VERSION: u32 = 1;
const MAX_MANIFEST: u64 = 1 << 20;
const MAX_DOCUMENT: u64 = 512 << 20;
const MAX_SOURCE: u64 = 256 << 20;

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("the project file could not be accessed: {0}")]
    Io(#[from] std::io::Error),
    #[error("this is not a FloorConvert project")]
    NotAProject,
    #[error("the project is damaged: {0}")]
    Damaged(String),
    #[error("the project was saved by a newer version of FloorConvert (format {0})")]
    Newer(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub document: Document,
    pub source: Option<SourceFile>,
    pub app_version: String,
    /// Seconds since the Unix epoch.
    pub created: u64,
    pub modified: u64,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    path: String,
    size: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    format: String,
    format_version: u32,
    schema_version: u32,
    app_version: String,
    created: u64,
    modified: u64,
    entries: Vec<Entry>,
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A single, plain path component that is safe as a ZIP entry and file name.
fn plain_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = base.chars().filter(|c| !c.is_control() && *c != ':').take(180).collect();
    if clean.trim_matches(['.', ' ']).is_empty() { "source".into() } else { clean }
}

/// Serialise a project into memory.
pub fn encode(project: &Project) -> Result<Vec<u8>, ProjectError> {
    let damaged = |e: serde_json::Error| ProjectError::Damaged(e.to_string());
    let document = serde_json::to_vec(&project.document).map_err(damaged)?;
    let mut files: Vec<(String, &[u8])> = vec![("document.json".into(), &document)];
    if let Some(s) = &project.source {
        files.push((format!("source/{}", plain_name(&s.file_name)), &s.bytes));
    }
    let manifest = Manifest {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        schema_version: project.document.schema_version,
        app_version: project.app_version.clone(),
        created: project.created,
        modified: project.modified,
        entries: files
            .iter()
            .map(|(path, b)| Entry { path: path.clone(), size: b.len() as u64, sha256: digest(b) })
            .collect(),
    };
    let manifest = serde_json::to_vec_pretty(&manifest).map_err(damaged)?;

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let zip_error = |e: zip::result::ZipError| ProjectError::Damaged(e.to_string());
    for (path, bytes) in std::iter::once(("manifest.json".to_string(), manifest.as_slice())).chain(files) {
        zip.start_file(path, options.large_file(bytes.len() as u64 > u64::from(u32::MAX - 1))).map_err(zip_error)?;
        zip.write_all(bytes)?;
    }
    Ok(zip.finish().map_err(zip_error)?.into_inner())
}

fn read_entry<R: Read + Seek>(zip: &mut ZipArchive<R>, path: &str, limit: u64) -> Result<Vec<u8>, ProjectError> {
    let file = zip.by_name(path).map_err(|_| ProjectError::Damaged(format!("{path} is missing")))?;
    let mut bytes = Vec::new();
    // Read with a hard limit: the declared size in the archive is not trusted.
    file.take(limit + 1).read_to_end(&mut bytes).map_err(|e| ProjectError::Damaged(format!("{path}: {e}")))?;
    if bytes.len() as u64 > limit {
        return Err(ProjectError::Damaged(format!("{path} is larger than allowed")));
    }
    Ok(bytes)
}

/// Parse a project. Every entry listed in the manifest is checksum verified;
/// nothing is ever extracted to disk.
pub fn decode(bytes: &[u8]) -> Result<Project, ProjectError> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| ProjectError::NotAProject)?;
    let manifest = read_entry(&mut zip, "manifest.json", MAX_MANIFEST).map_err(|_| ProjectError::NotAProject)?;
    let manifest: Manifest = serde_json::from_slice(&manifest).map_err(|_| ProjectError::NotAProject)?;
    if manifest.format != FORMAT {
        return Err(ProjectError::NotAProject);
    }
    if manifest.format_version > FORMAT_VERSION {
        return Err(ProjectError::Newer(manifest.format_version));
    }
    if manifest.schema_version > SCHEMA_VERSION {
        return Err(ProjectError::Newer(manifest.schema_version));
    }
    let mut document = None;
    let mut source = None;
    for entry in &manifest.entries {
        let (limit, is_document) = match entry.path.strip_prefix("source/") {
            Some(name) if name == plain_name(name) => (MAX_SOURCE, false),
            None if entry.path == "document.json" => (MAX_DOCUMENT, true),
            _ => return Err(ProjectError::Damaged(format!("unexpected entry '{}'", entry.path))),
        };
        let data = read_entry(&mut zip, &entry.path, limit)?;
        if data.len() as u64 != entry.size || digest(&data) != entry.sha256 {
            return Err(ProjectError::Damaged(format!("checksum mismatch in {}", entry.path)));
        }
        if is_document {
            let value: serde_json::Value =
                serde_json::from_slice(&data).map_err(|e| ProjectError::Damaged(e.to_string()))?;
            let value = migrate(value, manifest.schema_version)?;
            document = Some(serde_json::from_value(value).map_err(|e| ProjectError::Damaged(e.to_string()))?);
        } else {
            let name = entry.path.trim_start_matches("source/").to_string();
            source = Some(SourceFile { file_name: name, bytes: data });
        }
    }
    Ok(Project {
        document: document.ok_or_else(|| ProjectError::Damaged("document.json is not listed".into()))?,
        source,
        app_version: manifest.app_version,
        created: manifest.created,
        modified: manifest.modified,
    })
}

/// Upgrade a stored document to the current schema, one version at a time.
/// Schema 1 is the first released version, so there are no steps yet; older
/// numbers are rejected instead of being guessed at.
fn migrate(document: serde_json::Value, from: u32) -> Result<serde_json::Value, ProjectError> {
    match from {
        SCHEMA_VERSION => Ok(document),
        other => Err(ProjectError::Damaged(format!("unknown schema version {other}"))),
    }
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// Write bytes so that a crash leaves either the old or the new file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = sibling(path, &format!(".{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub fn backup_path(path: &Path) -> PathBuf {
    sibling(path, ".bak")
}

/// Save, keeping the previous readable version as the backup.
pub fn save(path: &Path, project: &Project) -> Result<(), ProjectError> {
    let bytes = encode(project)?;
    // Never replace a good backup with a damaged file.
    if let Ok(previous) = fs::read(path)
        && decode(&previous).is_ok()
    {
        write_atomic(&backup_path(path), &previous)?;
    }
    write_atomic(path, &bytes)?;
    Ok(())
}

#[derive(Debug)]
pub struct Loaded {
    pub project: Project,
    /// Set when the main file was unreadable and the backup was used.
    pub recovered_from_backup: Option<String>,
}

fn read_file(path: &Path) -> Result<Vec<u8>, ProjectError> {
    let limit = MAX_DOCUMENT + MAX_SOURCE;
    if fs::metadata(path)?.len() > limit {
        return Err(ProjectError::Damaged("the file is too large".into()));
    }
    Ok(fs::read(path)?)
}

/// Open a project, falling back to its backup if the file is damaged.
pub fn load(path: &Path) -> Result<Loaded, ProjectError> {
    let primary = read_file(path).and_then(|b| decode(&b));
    match primary {
        Ok(project) => Ok(Loaded { project, recovered_from_backup: None }),
        Err(ProjectError::Newer(v)) => Err(ProjectError::Newer(v)),
        Err(error) => match read_file(&backup_path(path)).and_then(|b| decode(&b)) {
            Ok(project) => Ok(Loaded { project, recovered_from_backup: Some(error.to_string()) }),
            Err(_) => Err(error),
        },
    }
}
