use std::collections::BTreeMap;

use geometry_engine::{BBox, Homography};
use serde::{Deserialize, Serialize};

use crate::{Calibration, Entity, EntityId, EntityKind, PreprocessParams, Provenance, ReviewState, Unit};

pub const SCHEMA_VERSION: u32 = 1;

pub mod layers {
    pub const WALL: &str = "A-WALL";
    pub const WALL_CENTER: &str = "A-WALL-CENTER";
    pub const DOOR: &str = "A-DOOR";
    pub const WINDOW: &str = "A-WINDOW";
    pub const COLUMN: &str = "A-COLUMN";
    pub const STAIR: &str = "A-STAIR";
    pub const ROOM: &str = "A-ROOM";
    pub const DIMS: &str = "A-DIMS";
    pub const TEXT: &str = "A-TEXT";
    pub const FURNITURE: &str = "A-FURNITURE";
    pub const UNCLASSIFIED: &str = "A-UNCLASSIFIED";
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    /// AutoCAD Color Index used on export.
    pub aci: u8,
    pub visible: bool,
    pub locked: bool,
}

fn default_layers() -> Vec<Layer> {
    [
        (layers::WALL, 7),
        (layers::WALL_CENTER, 8),
        (layers::DOOR, 4),
        (layers::WINDOW, 5),
        (layers::COLUMN, 2),
        (layers::STAIR, 6),
        (layers::ROOM, 9),
        (layers::DIMS, 3),
        (layers::TEXT, 7),
        (layers::FURNITURE, 8),
        (layers::UNCLASSIFIED, 1),
    ]
    .into_iter()
    .map(|(name, aci)| Layer { name: name.into(), aci, visible: true, locked: false })
    .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFormat {
    Png,
    Jpeg,
    Tiff,
    Bmp,
    Pdf,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceInfo {
    pub file_name: String,
    pub sha256: String,
    pub format: SourceFormat,
    /// Zero-based PDF page.
    #[serde(default)]
    pub page: u32,
    /// Render resolution for PDF pages.
    #[serde(default)]
    pub dpi: Option<f64>,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RecognitionInfo {
    pub pipeline_version: String,
    /// Identifier and checksum of the ML model, if one contributed.
    pub model: Option<String>,
    /// Dominant wall thickness in plan units.
    pub wall_thickness: Option<f64>,
    /// Human readable notes about decisions the pipeline took.
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueDecision {
    Confirmed,
    Dismissed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub schema_version: u32,
    pub name: String,
    pub source: Option<SourceInfo>,
    pub preprocessing: PreprocessParams,
    /// Source pixels → working pixels.
    pub source_to_working: Homography,
    pub working_size: (u32, u32),
    pub calibration: Calibration,
    pub display_unit: Unit,
    pub layers: Vec<Layer>,
    pub entities: BTreeMap<EntityId, Entity>,
    pub next_id: u64,
    #[serde(default)]
    pub issue_decisions: BTreeMap<String, IssueDecision>,
    #[serde(default)]
    pub recognition: RecognitionInfo,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            name: "Untitled".into(),
            source: None,
            preprocessing: PreprocessParams::default(),
            source_to_working: Homography::IDENTITY,
            working_size: (0, 0),
            calibration: Calibration::default(),
            display_unit: Unit::Mm,
            layers: default_layers(),
            entities: BTreeMap::new(),
            next_id: 1,
            issue_decisions: BTreeMap::new(),
            recognition: RecognitionInfo::default(),
        }
    }
}

impl Document {
    pub fn allocate_id(&mut self) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Add an entity directly, bypassing history. Used while building a new
    /// recognition result; interactive edits go through [`crate::Editor`].
    pub fn push(&mut self, kind: EntityKind, provenance: Provenance, confidence: Option<f64>) -> EntityId {
        let id = self.allocate_id();
        let layer = kind.default_layer().to_string();
        self.entities.insert(
            id,
            Entity {
                id,
                layer,
                kind,
                provenance,
                confidence,
                review: ReviewState::Unreviewed,
                user_modified: false,
                revision: 0,
            },
        );
        id
    }

    pub fn entity(&self, id: EntityId) -> Option<&Entity> {
        self.entities.get(&id)
    }

    pub fn layer(&self, name: &str) -> Option<&Layer> {
        self.layers.iter().find(|l| l.name == name)
    }

    /// Entities that are not rejected by the user.
    pub fn active_entities(&self) -> impl Iterator<Item = &Entity> {
        self.entities.values().filter(|e| e.review != ReviewState::Rejected)
    }

    pub fn bbox(&self) -> BBox {
        let mut b = BBox::empty();
        for e in self.entities.values() {
            b.union(e.kind.bbox());
        }
        b
    }
}
