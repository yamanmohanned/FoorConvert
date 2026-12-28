//! Transactional, reversible editing. Every user mutation is a [`Transaction`]
//! made of before/after pairs, so undo is exact by construction.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    Calibration, Document, Entity, EntityId, EntityKind, IssueDecision, Layer, Method, Provenance, ReviewState, Unit,
};

#[derive(Debug, Error, PartialEq)]
pub enum EditError {
    #[error("entity {0} does not exist")]
    Missing(u64),
    #[error("layer '{0}' does not exist")]
    UnknownLayer(String),
    #[error("layer '{0}' is locked")]
    Locked(String),
    #[error("{0}")]
    Invalid(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Change {
    Entity { id: EntityId, before: Option<Box<Entity>>, after: Option<Box<Entity>> },
    Layer { before: Layer, after: Layer },
    Calibration { before: Calibration, after: Calibration },
    DisplayUnit { before: Unit, after: Unit },
    Decision { key: String, before: Option<IssueDecision>, after: Option<IssueDecision> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transaction {
    pub label: String,
    pub changes: Vec<Change>,
}

impl Document {
    fn apply_change(&mut self, change: &Change, forward: bool) {
        match change {
            Change::Entity { id, before, after } => {
                match if forward { after } else { before } {
                    Some(e) => self.entities.insert(*id, (**e).clone()),
                    None => self.entities.remove(id),
                };
            }
            Change::Layer { before, after } => {
                let v = if forward { after } else { before };
                if let Some(l) = self.layers.iter_mut().find(|l| l.name == v.name) {
                    *l = v.clone();
                }
            }
            Change::Calibration { before, after } => {
                self.calibration = if forward { after } else { before }.clone();
            }
            Change::DisplayUnit { before, after } => {
                self.display_unit = if forward { *after } else { *before };
            }
            Change::Decision { key, before, after } => {
                match if forward { after } else { before } {
                    Some(d) => self.issue_decisions.insert(key.clone(), *d),
                    None => self.issue_decisions.remove(key),
                };
            }
        }
    }

    pub fn apply(&mut self, tx: &Transaction) {
        for c in &tx.changes {
            self.apply_change(c, true);
        }
    }

    pub fn revert(&mut self, tx: &Transaction) {
        for c in tx.changes.iter().rev() {
            self.apply_change(c, false);
        }
    }
}

/// Collects changes against a working copy of the document.
pub struct TransactionBuilder<'a> {
    doc: &'a mut Document,
    changes: Vec<Change>,
}

impl TransactionBuilder<'_> {
    pub fn doc(&self) -> &Document {
        self.doc
    }

    fn record(&mut self, change: Change) {
        self.doc.apply_change(&change, true);
        self.changes.push(change);
    }

    fn editable(&self, id: EntityId) -> Result<Entity, EditError> {
        let e = self.doc.entity(id).ok_or(EditError::Missing(id.0))?;
        if self.doc.layer(&e.layer).is_some_and(|l| l.locked) {
            return Err(EditError::Locked(e.layer.clone()));
        }
        Ok(e.clone())
    }

    fn check_layer(&self, name: &str) -> Result<(), EditError> {
        match self.doc.layer(name) {
            None => Err(EditError::UnknownLayer(name.into())),
            Some(l) if l.locked => Err(EditError::Locked(name.into())),
            Some(_) => Ok(()),
        }
    }

    /// Create a user-authored entity.
    pub fn add(&mut self, kind: EntityKind) -> Result<EntityId, EditError> {
        validate_kind(&kind)?;
        let layer = kind.default_layer().to_string();
        self.check_layer(&layer)?;
        let id = self.doc.allocate_id();
        let entity = Entity {
            id,
            layer,
            kind,
            provenance: Provenance { method: Method::Manual, source_region: None },
            confidence: None,
            review: ReviewState::Confirmed,
            user_modified: true,
            revision: 0,
        };
        self.record(Change::Entity { id, before: None, after: Some(Box::new(entity)) });
        Ok(id)
    }

    /// Insert a copy of `template` (keeping provenance) under a new id.
    pub fn add_derived(&mut self, template: &Entity, kind: EntityKind) -> Result<EntityId, EditError> {
        validate_kind(&kind)?;
        let id = self.doc.allocate_id();
        let entity = Entity { id, kind, user_modified: true, revision: 0, ..template.clone() };
        self.record(Change::Entity { id, before: None, after: Some(Box::new(entity)) });
        Ok(id)
    }

    pub fn update(&mut self, id: EntityId, f: impl FnOnce(&mut Entity)) -> Result<(), EditError> {
        let before = self.editable(id)?;
        let mut after = before.clone();
        f(&mut after);
        after.id = id;
        if after == before {
            return Ok(());
        }
        validate_kind(&after.kind)?;
        if after.layer != before.layer {
            self.check_layer(&after.layer)?;
        }
        after.revision = before.revision + 1;
        if after.kind != before.kind || after.layer != before.layer {
            after.user_modified = true;
        }
        self.record(Change::Entity { id, before: Some(Box::new(before)), after: Some(Box::new(after)) });
        Ok(())
    }

    pub fn remove(&mut self, id: EntityId) -> Result<(), EditError> {
        let before = self.editable(id)?;
        self.record(Change::Entity { id, before: Some(Box::new(before)), after: None });
        Ok(())
    }

    pub fn set_layer_state(&mut self, name: &str, visible: bool, locked: bool) -> Result<(), EditError> {
        let before = self.doc.layer(name).cloned().ok_or_else(|| EditError::UnknownLayer(name.into()))?;
        let after = Layer { visible, locked, ..before.clone() };
        if after != before {
            self.record(Change::Layer { before, after });
        }
        Ok(())
    }

    pub fn set_calibration(&mut self, after: Calibration) -> Result<(), EditError> {
        if after.references.iter().any(|r| !r.is_valid()) {
            return Err(EditError::Invalid(
                "calibration references need two distinct points and a positive distance".into(),
            ));
        }
        let before = self.doc.calibration.clone();
        if before != after {
            self.record(Change::Calibration { before, after });
        }
        Ok(())
    }

    pub fn set_display_unit(&mut self, after: Unit) {
        let before = self.doc.display_unit;
        if before != after {
            self.record(Change::DisplayUnit { before, after });
        }
    }

    pub fn set_decision(&mut self, key: &str, after: Option<IssueDecision>) {
        let before = self.doc.issue_decisions.get(key).copied();
        if before != after {
            self.record(Change::Decision { key: key.into(), before, after });
        }
    }
}

/// Reject geometry that would corrupt the drawing.
fn validate_kind(kind: &EntityKind) -> Result<(), EditError> {
    let bbox = kind.bbox();
    let bad = |m: &str| Err(EditError::Invalid(m.into()));
    if !bbox.is_empty() && !(bbox.min.is_finite() && bbox.max.is_finite()) {
        return bad("geometry contains non-finite coordinates");
    }
    match kind {
        EntityKind::Line { a, b } if a.distance(*b) < 1e-6 => bad("line has zero length"),
        EntityKind::Wall { axis, thickness } => {
            if axis.length() < 1e-6 {
                bad("wall has zero length")
            } else if !(thickness.is_finite() && *thickness > 0.0) {
                bad("wall thickness must be positive")
            } else {
                Ok(())
            }
        }
        EntityKind::Polyline { points, .. } if points.len() < 2 => bad("polyline needs two points"),
        EntityKind::Circle { radius, .. } if !(*radius > 0.0) => bad("radius must be positive"),
        EntityKind::Arc { arc } if !(arc.radius > 0.0 && arc.sweep > 0.0) => bad("arc is degenerate"),
        EntityKind::Door { .. } | EntityKind::Window { .. } | EntityKind::Opening { .. }
            if kind.hosted().is_some_and(|s| s.width() < 1e-6 || !(s.thickness > 0.0)) =>
        {
            bad("opening has zero width or thickness")
        }
        _ => Ok(()),
    }
}

const HISTORY_LIMIT: usize = 500;

/// A document with its undo and redo stacks.
#[derive(Default)]
pub struct Editor {
    doc: Document,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    /// Incremented on every committed change, undo or redo.
    version: u64,
}

impl Editor {
    pub fn new(doc: Document) -> Self {
        Self { doc, undo: Vec::new(), redo: Vec::new(), version: 0 }
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|t| t.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|t| t.label.as_str())
    }

    /// Run `edit` atomically: either every change is committed or none is.
    pub fn transact<T>(
        &mut self,
        label: &str,
        edit: impl FnOnce(&mut TransactionBuilder<'_>) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        let next_id = self.doc.next_id;
        let mut builder = TransactionBuilder { doc: &mut self.doc, changes: Vec::new() };
        let result = edit(&mut builder);
        let changes = std::mem::take(&mut builder.changes);
        let tx = Transaction { label: label.into(), changes };
        match result {
            Ok(value) => {
                if !tx.changes.is_empty() {
                    self.undo.push(tx);
                    if self.undo.len() > HISTORY_LIMIT {
                        self.undo.remove(0);
                    }
                    self.redo.clear();
                    self.version += 1;
                }
                Ok(value)
            }
            Err(e) => {
                self.doc.revert(&tx);
                self.doc.next_id = next_id;
                Err(e)
            }
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(tx) = self.undo.pop() else { return false };
        self.doc.revert(&tx);
        self.redo.push(tx);
        self.version += 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(tx) = self.redo.pop() else { return false };
        self.doc.apply(&tx);
        self.undo.push(tx);
        self.version += 1;
        true
    }
}
