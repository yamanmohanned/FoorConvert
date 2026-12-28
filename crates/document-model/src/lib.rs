//! The versioned FloorConvert drawing model and its transactional editing.
//!
//! All geometry is in plan units (working-image pixels, y up). World
//! dimensions exist only through [`Calibration`].

mod calibration;
mod document;
mod edit;
mod entity;
mod preprocess;

pub use calibration::{Calibration, CalibrationStatus, Reference, ReferenceKind, Unit};
pub use document::{
    Document, IssueDecision, Layer, RecognitionInfo, SCHEMA_VERSION, SourceFormat, SourceInfo, layers,
};
pub use edit::{Change, EditError, Editor, Transaction, TransactionBuilder};
pub use entity::{
    ColumnShape, Door, Entity, EntityId, EntityKind, Hinge, HostedSpan, Method, Provenance, ReviewState, WallAxis,
};
pub use preprocess::{CropRect, PreprocessParams, Threshold};

pub use geometry_engine as geom;
