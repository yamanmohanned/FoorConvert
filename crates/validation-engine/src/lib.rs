//! Quality inspection of a reconstructed drawing.
//!
//! Every rule reports the entities it concerns and a stable key, so that a
//! user's decision (confirm or dismiss) survives further editing and saving.
//! Severities:
//!
//! * `Error` – the drawing or an export of it would be wrong or broken.
//! * `Warning` – likely a recognition or drafting mistake; review it.
//! * `Info` – something the user should know, not necessarily a defect.

mod rules;

use document_model::geom::Point;
use document_model::{Document, EntityId, IssueDecision};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    InvalidGeometry,
    DuplicateGeometry,
    DisconnectedWall,
    CrossingWalls,
    SelfIntersection,
    NoRooms,
    WallThickness,
    UnhostedOpening,
    OpeningWidth,
    LowConfidence,
    Uncalibrated,
    CalibrationConflict,
    DimensionConflict,
    Unclassified,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Issue {
    /// Stable identity of this finding across edits that do not touch it.
    pub key: String,
    pub rule: Rule,
    pub severity: Severity,
    pub message: String,
    pub entities: Vec<EntityId>,
    /// Where to look, in plan coordinates.
    pub location: Option<Point>,
    pub decision: Option<IssueDecision>,
}

/// Run every rule. Results are ordered by severity, rule and key, so the same
/// document always yields the same list.
pub fn validate(doc: &Document) -> Vec<Issue> {
    let mut issues = rules::run(doc);
    for issue in &mut issues {
        issue.decision = doc.issue_decisions.get(&issue.key).copied();
    }
    issues.sort_by(|a, b| (a.severity, a.rule, &a.key).cmp(&(b.severity, b.rule, &b.key)));
    issues
}

/// Counts of issues that still need attention.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
}

pub fn summarise(issues: &[Issue]) -> Summary {
    let mut s = Summary::default();
    for i in issues.iter().filter(|i| i.decision.is_none()) {
        match i.severity {
            Severity::Error => s.errors += 1,
            Severity::Warning => s.warnings += 1,
            Severity::Info => s.infos += 1,
        }
    }
    s
}
