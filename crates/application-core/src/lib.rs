//! Orchestration shared by the desktop application and the command line tool:
//! import, conversion jobs, editing sessions and export.

pub mod app;
pub mod commands;
pub mod dimensions;
pub mod pipeline;
mod raster_text;
mod recent;
pub mod session;
pub mod source;
pub mod view;

pub use app::{App, Reply};
pub use commands::{Command, Outcome};
pub use recent::RecentProject;
pub use session::{Session, SessionError};
pub use view::DocumentView;

pub use pipeline::{ConvertOptions, Converted, Progress, convert};
pub use source::{SourceAsset, SourceError};

/// Application version recorded in projects and exports.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
