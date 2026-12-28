//! Orchestration shared by the desktop application and the command line tool:
//! import, conversion jobs, editing sessions and export.

pub mod dimensions;
pub mod pipeline;
pub mod source;

pub use pipeline::{ConvertOptions, Converted, Progress, convert};
pub use source::{SourceAsset, SourceError};

/// Application version recorded in projects and exports.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
