//! One open project: the imported source, the editable document and its
//! history, independent of any user interface.

use std::time::{SystemTime, UNIX_EPOCH};

use cad_export::{Export, ExportError, ExportOptions, Format, export};
use document_model::{Document, EditError, Editor, PreprocessParams};
use image_processing::{encode_png_gray, preprocess, rebuild};
use project_format::{Project, ProjectError, SourceFile};
use thiserror::Error;

use crate::APP_VERSION;
use crate::commands::{self, Command, Outcome};
use crate::pipeline::Converted;
use crate::source::{SourceAsset, SourceError};
use crate::view::{DocumentView, document_view};

#[derive(Debug, Error)]
pub enum SessionError {
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Export(#[from] ExportError),
    #[error("import a floor plan first")]
    NoSource,
    #[error("the image could not be encoded: {0}")]
    Image(String),
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[derive(Default)]
pub struct Session {
    editor: Editor,
    source: Option<SourceAsset>,
    /// PNG of the preprocessed image shown under the vectors.
    working_png: Option<Vec<u8>>,
    saved_version: u64,
    created: u64,
    has_document: bool,
}

fn working_png(
    source: &SourceAsset,
    page: u32,
    dpi: f64,
    params: &PreprocessParams,
) -> Result<Vec<u8>, SessionError> {
    let raster = source.raster(page, dpi)?.gray();
    let out = preprocess(&raster, params);
    encode_png_gray(&out.gray).map_err(|e| SessionError::Image(e.to_string()))
}

/// The image a stored document's geometry was drawn over.
fn stored_working_png(
    source: &SourceAsset,
    page: u32,
    dpi: f64,
    document: &Document,
) -> Result<Vec<u8>, SessionError> {
    let raster = source.raster(page, dpi)?.gray();
    let params = &document.preprocessing;
    let gray = rebuild(&raster, params, &document.source_to_working, document.working_size)
        .unwrap_or_else(|| preprocess(&raster, params).gray);
    encode_png_gray(&gray).map_err(|e| SessionError::Image(e.to_string()))
}

impl Session {
    pub fn new() -> Self {
        Self { created: now(), ..Default::default() }
    }

    /// Replace the session with a newly imported original. The bytes are kept
    /// unmodified.
    pub fn import(&mut self, file_name: &str, bytes: Vec<u8>) -> Result<&SourceAsset, SessionError> {
        let source = SourceAsset::new(file_name, bytes)?;
        *self = Self::new();
        Ok(self.source.insert(source))
    }

    pub fn source(&self) -> Option<&SourceAsset> {
        self.source.as_ref()
    }

    /// Show what preprocessing would produce, without applying it.
    pub fn preview(&self, page: u32, dpi: f64, params: &PreprocessParams) -> Result<Vec<u8>, SessionError> {
        working_png(self.source.as_ref().ok_or(SessionError::NoSource)?, page, dpi, params)
    }

    /// Adopt the result of a conversion. History starts again.
    pub fn set_converted(&mut self, converted: Converted) -> Result<(), SessionError> {
        self.working_png = Some(encode_png_gray(&converted.working).map_err(|e| SessionError::Image(e.to_string()))?);
        self.editor = Editor::new(converted.document);
        self.has_document = true;
        // A fresh recognition result is unsaved work.
        self.saved_version = u64::MAX;
        Ok(())
    }

    pub fn has_document(&self) -> bool {
        self.has_document
    }

    pub fn document(&self) -> &Document {
        self.editor.doc()
    }

    pub fn working_image(&self) -> Option<&[u8]> {
        self.working_png.as_deref()
    }

    pub fn is_dirty(&self) -> bool {
        self.has_document && self.editor.version() != self.saved_version
    }

    pub fn view(&self) -> Option<DocumentView> {
        self.has_document.then(|| document_view(&self.editor, self.is_dirty()))
    }

    pub fn execute(&mut self, command: &Command) -> Result<Outcome, SessionError> {
        if !self.has_document {
            return Err(SessionError::NoSource);
        }
        Ok(commands::run(&mut self.editor, command)?)
    }

    pub fn undo(&mut self) -> bool {
        self.editor.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.editor.redo()
    }

    pub fn export(&self, format: Format, options: &ExportOptions) -> Result<Export, SessionError> {
        if !self.has_document {
            return Err(SessionError::NoSource);
        }
        Ok(export(self.editor.doc(), format, options)?)
    }

    pub fn project(&self) -> Result<Project, SessionError> {
        if !self.has_document {
            return Err(SessionError::NoSource);
        }
        Ok(Project {
            document: self.editor.doc().clone(),
            source: self
                .source
                .as_ref()
                .map(|s| SourceFile { file_name: s.file_name.clone(), bytes: s.bytes.as_ref().clone() }),
            app_version: APP_VERSION.into(),
            created: self.created,
            modified: now(),
        })
    }

    pub fn mark_saved(&mut self) {
        self.saved_version = self.editor.version();
    }

    /// Open a stored project. `saved` is false for recovered autosaves.
    pub fn open(&mut self, project: Project, saved: bool) -> Result<(), SessionError> {
        let source = project.source.map(|s| SourceAsset::new(&s.file_name, s.bytes)).transpose()?;
        let working = match (&source, &project.document.source) {
            (Some(source), Some(info)) => Some(stored_working_png(
                source,
                info.page,
                info.dpi.unwrap_or(pdf_import::DEFAULT_DPI),
                &project.document,
            )?),
            _ => None,
        };
        self.editor = Editor::new(project.document);
        self.source = source;
        self.working_png = working;
        self.created = project.created;
        self.has_document = true;
        self.saved_version = if saved { 0 } else { u64::MAX };
        Ok(())
    }
}
