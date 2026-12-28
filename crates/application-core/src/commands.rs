//! Editing commands. Each command is one transaction: it either applies
//! completely, together with the consequences for hosted openings and rooms,
//! or not at all.

use document_model::geom::{Point, Polygon, Segment, Tolerances};
use document_model::{
    Calibration, ColumnShape, Door, EditError, Editor, EntityId, EntityKind, Hinge, HostedSpan, IssueDecision,
    Method, Provenance, Reference, ReferenceKind, ReviewState, TransactionBuilder, Unit, WallAxis,
};
use serde::{Deserialize, Serialize};
use topology_engine::{WallDraft, find_rooms};

/// Geometry shorter than this (plan units) is treated as degenerate.
const MIN_LENGTH: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningType {
    Door,
    Window,
    Opening,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    A,
    B,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    AddWall {
        a: Point,
        b: Point,
        thickness: f64,
    },
    AddLine {
        a: Point,
        b: Point,
    },
    AddColumn {
        center: Point,
        radius: f64,
    },
    /// Place an opening on a straight wall, centred on the projection of `at`.
    InsertOpening {
        wall: EntityId,
        at: Point,
        width: f64,
        kind: OpeningType,
    },
    Move {
        ids: Vec<EntityId>,
        dx: f64,
        dy: f64,
    },
    Rotate {
        ids: Vec<EntityId>,
        center: Point,
        degrees: f64,
    },
    Delete {
        ids: Vec<EntityId>,
    },
    Split {
        id: EntityId,
        at: Point,
    },
    Join {
        a: EntityId,
        b: EntityId,
    },
    /// Cut `id` where `cutter` crosses it, removing the side containing `pick`.
    Trim {
        id: EntityId,
        cutter: EntityId,
        pick: Point,
    },
    /// Lengthen the nearer end of `id` to meet the line of `target`.
    Extend {
        id: EntityId,
        target: EntityId,
    },
    /// Numeric or dragged end point editing of a line or straight wall. With
    /// `keep_joined`, wall ends meeting at the old position follow.
    SetEndpoint {
        id: EntityId,
        end: End,
        point: Point,
        keep_joined: bool,
    },
    SetThickness {
        ids: Vec<EntityId>,
        thickness: f64,
    },
    SetDoor {
        id: EntityId,
        hinge: Hinge,
        swing: i8,
        leaves: u8,
        open_angle_deg: f64,
    },
    SetOpeningWidth {
        id: EntityId,
        width: f64,
    },
    SetOpeningType {
        id: EntityId,
        kind: OpeningType,
    },
    SetLabel {
        id: EntityId,
        text: String,
    },
    /// Turn lines into walls (correcting a missed wall).
    LinesToWalls {
        ids: Vec<EntityId>,
        thickness: f64,
    },
    SetLayer {
        ids: Vec<EntityId>,
        layer: String,
    },
    SetReview {
        ids: Vec<EntityId>,
        state: ReviewState,
    },
    SetLayerState {
        layer: String,
        visible: bool,
        locked: bool,
    },
    Calibrate {
        p1: Point,
        p2: Point,
        distance: f64,
        unit: Unit,
        replace: bool,
        kind: ReferenceKind,
    },
    ClearCalibration,
    SetDisplayUnit {
        unit: Unit,
    },
    DecideIssue {
        key: String,
        decision: Option<IssueDecision>,
    },
}

impl Command {
    fn label(&self) -> &'static str {
        match self {
            Command::AddWall { .. } => "Draw wall",
            Command::AddLine { .. } => "Draw line",
            Command::AddColumn { .. } => "Add column",
            Command::InsertOpening { kind: OpeningType::Door, .. } => "Insert door",
            Command::InsertOpening { kind: OpeningType::Window, .. } => "Insert window",
            Command::InsertOpening { .. } => "Insert opening",
            Command::Move { .. } => "Move",
            Command::Rotate { .. } => "Rotate",
            Command::Delete { .. } => "Delete",
            Command::Split { .. } => "Split",
            Command::Join { .. } => "Join",
            Command::Trim { .. } => "Trim",
            Command::Extend { .. } => "Extend",
            Command::SetEndpoint { .. } => "Edit end point",
            Command::SetThickness { .. } => "Change thickness",
            Command::SetDoor { .. } => "Edit door",
            Command::SetOpeningWidth { .. } => "Change width",
            Command::SetOpeningType { .. } => "Change opening type",
            Command::SetLabel { .. } => "Edit label",
            Command::LinesToWalls { .. } => "Convert to walls",
            Command::SetLayer { .. } => "Change layer",
            Command::SetReview { .. } => "Review",
            Command::SetLayerState { .. } => "Layer settings",
            Command::Calibrate { .. } => "Set scale",
            Command::ClearCalibration => "Clear scale",
            Command::SetDisplayUnit { .. } => "Change unit",
            Command::DecideIssue { .. } => "Review finding",
        }
    }

    fn may_change_walls(&self) -> bool {
        !matches!(
            self,
            Command::AddLine { .. }
                | Command::AddColumn { .. }
                | Command::SetDoor { .. }
                | Command::SetOpeningWidth { .. }
                | Command::SetOpeningType { .. }
                | Command::SetLabel { .. }
                | Command::SetLayer { .. }
                | Command::SetLayerState { .. }
                | Command::Calibrate { .. }
                | Command::ClearCalibration
                | Command::SetDisplayUnit { .. }
                | Command::DecideIssue { .. }
        )
    }
}

/// What a command did.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Outcome {
    /// Entities created by the command, so the workspace can select them.
    pub created: Vec<EntityId>,
}

fn invalid<T>(message: impl Into<String>) -> Result<T, EditError> {
    Err(EditError::Invalid(message.into()))
}

fn finite(points: &[Point]) -> Result<(), EditError> {
    if points.iter().all(|p| p.is_finite() && p.x.abs() < 1e9 && p.y.abs() < 1e9) {
        Ok(())
    } else {
        invalid("coordinates are out of range")
    }
}

fn kind_of(tx: &TransactionBuilder, id: EntityId) -> Result<EntityKind, EditError> {
    Ok(tx.doc().entity(id).ok_or(EditError::Missing(id.0))?.kind.clone())
}

/// The straight geometry of a line or wall.
fn straight(tx: &TransactionBuilder, id: EntityId) -> Result<Segment, EditError> {
    match kind_of(tx, id)? {
        EntityKind::Line { a, b } | EntityKind::Wall { axis: WallAxis::Line(Segment { a, b }), .. } => {
            Ok(Segment::new(a, b))
        }
        _ => invalid("this works on straight lines and walls only"),
    }
}

fn set_straight(tx: &mut TransactionBuilder, id: EntityId, s: Segment) -> Result<(), EditError> {
    if s.length() < MIN_LENGTH {
        return invalid("the result would have no length");
    }
    tx.update(id, |e| match &mut e.kind {
        EntityKind::Line { a, b } => {
            *a = s.a;
            *b = s.b;
        }
        EntityKind::Wall { axis, .. } => *axis = WallAxis::Line(s),
        _ => {}
    })
}

fn hosted_on(tx: &TransactionBuilder, wall: EntityId) -> Vec<(EntityId, HostedSpan)> {
    tx.doc()
        .entities
        .values()
        .filter_map(|e| e.kind.hosted().filter(|h| h.host == Some(wall)).map(|h| (e.id, *h)))
        .collect()
}

fn rehost(tx: &mut TransactionBuilder, opening: EntityId, wall: EntityId) -> Result<(), EditError> {
    tx.update(opening, |e| {
        if let Some(h) = e.kind.hosted_mut() {
            h.host = Some(wall);
        }
    })
}

fn opening_kind(kind: OpeningType, span: HostedSpan) -> EntityKind {
    match kind {
        OpeningType::Door => {
            EntityKind::Door { door: Door { span, hinge: Hinge::A, swing: 1, leaves: 1, open_angle_deg: 90.0 } }
        }
        OpeningType::Window => EntityKind::Window { span },
        OpeningType::Opening => EntityKind::Opening { span },
    }
}

/// A span of `width` on `wall`, centred as close to `at` as the wall allows.
fn place_span(wall: Segment, thickness: f64, at: Point, width: f64, host: EntityId) -> Result<HostedSpan, EditError> {
    let length = wall.length();
    if !(width.is_finite() && width > MIN_LENGTH) || width > length {
        return invalid("the opening does not fit on this wall");
    }
    let centre = (wall.project(at) * length).clamp(width / 2.0, length - width / 2.0);
    let dir = wall.direction();
    Ok(HostedSpan {
        a: wall.a + dir * (centre - width / 2.0),
        b: wall.a + dir * (centre + width / 2.0),
        thickness,
        host: Some(host),
    })
}

fn overlaps(tx: &TransactionBuilder, wall: EntityId, skip: Option<EntityId>, span: &HostedSpan) -> bool {
    hosted_on(tx, wall)
        .iter()
        .any(|(id, other)| Some(*id) != skip && span.segment().overlap_length(&other.segment()) > MIN_LENGTH)
}

fn split(tx: &mut TransactionBuilder, id: EntityId, at: Point) -> Result<EntityId, EditError> {
    let s = straight(tx, id)?;
    let t = s.project(at).clamp(0.0, 1.0);
    let cut = s.point_at(t);
    if cut.distance(s.a) < MIN_LENGTH || cut.distance(s.b) < MIN_LENGTH {
        return invalid("the split point is at the end of the object");
    }
    let hosted = hosted_on(tx, id);
    let along = |p: Point| s.project(p);
    if hosted.iter().any(|(_, h)| along(h.a).min(along(h.b)) < t - 1e-9 && along(h.a).max(along(h.b)) > t + 1e-9) {
        return invalid("an opening spans the split point");
    }
    let template = tx.doc().entity(id).ok_or(EditError::Missing(id.0))?.clone();
    let mut second = template.kind.clone();
    match &mut second {
        EntityKind::Line { a, .. } => *a = cut,
        EntityKind::Wall { axis, .. } => *axis = WallAxis::Line(Segment::new(cut, s.b)),
        _ => {}
    }
    set_straight(tx, id, Segment::new(s.a, cut))?;
    let new = tx.add_derived(&template, second)?;
    for (opening, h) in hosted {
        if along(h.a.midpoint(h.b)) > t {
            rehost(tx, opening, new)?;
        }
    }
    Ok(new)
}

fn join(tx: &mut TransactionBuilder, a: EntityId, b: EntityId) -> Result<(), EditError> {
    if a == b {
        return invalid("select two different objects");
    }
    let (s, o) = (straight(tx, a)?, straight(tx, b)?);
    let (ka, kb) = (kind_of(tx, a)?, kind_of(tx, b)?);
    let thickness = |k: &EntityKind| match k {
        EntityKind::Wall { thickness, .. } => Some(*thickness),
        _ => None,
    };
    if thickness(&ka).is_some() != thickness(&kb).is_some() {
        return invalid("a wall can only be joined with a wall");
    }
    let limit = thickness(&ka).unwrap_or(2.0).max(thickness(&kb).unwrap_or(2.0));
    if s.angle_between(&o) > 3f64.to_radians() || s.line_distance(o.midpoint()) > limit.max(2.0) {
        return invalid("the two objects are not on one line");
    }
    let base = if s.length() >= o.length() { s } else { o };
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for p in [s.a, s.b, o.a, o.b] {
        let u = (p - base.a).dot(base.direction());
        lo = lo.min(u);
        hi = hi.max(u);
    }
    let merged = Segment::new(base.a + base.direction() * lo, base.a + base.direction() * hi);
    let openings = hosted_on(tx, b);
    set_straight(tx, a, merged)?;
    for (opening, _) in openings {
        rehost(tx, opening, a)?;
    }
    tx.remove(b)
}

fn line_meet(tx: &TransactionBuilder, id: EntityId, other: EntityId) -> Result<(Segment, Point), EditError> {
    let (s, o) = (straight(tx, id)?, straight(tx, other)?);
    let x = s.line_intersection(&o).ok_or_else(|| EditError::Invalid("the two objects are parallel".into()))?;
    Ok((s, x.point))
}

fn execute(tx: &mut TransactionBuilder, command: &Command) -> Result<Outcome, EditError> {
    let mut out = Outcome::default();
    match command {
        Command::AddWall { a, b, thickness } => {
            finite(&[*a, *b])?;
            let axis = WallAxis::Line(Segment::new(*a, *b));
            if axis.length() < MIN_LENGTH {
                return invalid("the wall is too short");
            }
            out.created.push(tx.add(EntityKind::Wall { axis, thickness: *thickness })?);
        }
        Command::AddLine { a, b } => {
            finite(&[*a, *b])?;
            out.created.push(tx.add(EntityKind::Line { a: *a, b: *b })?);
        }
        Command::AddColumn { center, radius } => {
            finite(&[*center])?;
            if !(radius.is_finite() && *radius > MIN_LENGTH) {
                return invalid("the radius must be positive");
            }
            let column = ColumnShape::Round { center: *center, radius: *radius };
            out.created.push(tx.add(EntityKind::Column { column })?);
        }
        Command::InsertOpening { wall, at, width, kind } => {
            finite(&[*at])?;
            let EntityKind::Wall { axis: WallAxis::Line(s), thickness } = kind_of(tx, *wall)? else {
                return invalid("openings can be placed on straight walls only");
            };
            let span = place_span(s, thickness, *at, *width, *wall)?;
            if overlaps(tx, *wall, None, &span) {
                return invalid("there is already an opening at this position");
            }
            out.created.push(tx.add(opening_kind(*kind, span))?);
        }
        Command::Move { ids, dx, dy } => {
            let d = Point::new(*dx, *dy);
            finite(&[d])?;
            let mut all = ids.clone();
            // Hosted openings travel with their wall.
            for id in ids {
                all.extend(hosted_on(tx, *id).into_iter().map(|h| h.0));
            }
            all.sort_unstable();
            all.dedup();
            for &id in &all {
                let kind = kind_of(tx, id)?;
                let moved_alone = kind.hosted().and_then(|h| h.host).filter(|host| !all.contains(host));
                match moved_alone.map(|host| Ok::<_, EditError>((host, kind_of(tx, host)?))).transpose()? {
                    // An opening on its own slides along its wall.
                    Some((host, EntityKind::Wall { axis: WallAxis::Line(s), thickness })) => {
                        let h = kind.hosted().copied().ok_or(EditError::Missing(id.0))?;
                        let span = place_span(s, thickness, h.midpoint() + d, h.width(), host)?;
                        if overlaps(tx, host, Some(id), &span) {
                            return invalid("the opening would overlap another one");
                        }
                        tx.update(id, |e| {
                            if let Some(h) = e.kind.hosted_mut() {
                                *h = span;
                            }
                        })?;
                    }
                    _ => tx.update(id, |e| e.kind.map_points(&|p| p + d, 0.0))?,
                }
            }
        }
        Command::Rotate { ids, center, degrees } => {
            finite(&[*center])?;
            if !degrees.is_finite() {
                return invalid("the angle is not a number");
            }
            let angle = degrees.to_radians();
            let mut all = ids.clone();
            for id in ids {
                all.extend(hosted_on(tx, *id).into_iter().map(|h| h.0));
            }
            all.sort_unstable();
            all.dedup();
            for &id in &all {
                if kind_of(tx, id)?.hosted().and_then(|h| h.host).is_some_and(|host| !all.contains(&host)) {
                    return invalid("rotate the wall that holds this opening instead");
                }
                tx.update(id, |e| e.kind.map_points(&|p| p.rotate_about(*center, angle), angle))?;
            }
        }
        Command::Delete { ids } => {
            let mut all = ids.clone();
            for id in ids {
                all.extend(hosted_on(tx, *id).into_iter().map(|h| h.0));
            }
            all.sort_unstable();
            all.dedup();
            for id in all {
                tx.remove(id)?;
            }
        }
        Command::Split { id, at } => {
            finite(&[*at])?;
            out.created.push(split(tx, *id, *at)?);
        }
        Command::Join { a, b } => join(tx, *a, *b)?,
        Command::Trim { id, cutter, pick } => {
            finite(&[*pick])?;
            let (s, x) = line_meet(tx, *id, *cutter)?;
            let t = s.project(x);
            if !(1e-6..=1.0 - 1e-6).contains(&t) {
                return invalid("the cutting object does not cross this one");
            }
            let keep = if s.project(*pick) < t { Segment::new(x, s.b) } else { Segment::new(s.a, x) };
            let lost = |h: &HostedSpan| keep.distance_to(h.a) > MIN_LENGTH || keep.distance_to(h.b) > MIN_LENGTH;
            for (opening, h) in hosted_on(tx, *id) {
                if lost(&h) {
                    tx.remove(opening)?;
                }
            }
            set_straight(tx, *id, keep)?;
        }
        Command::Extend { id, target } => {
            let (s, x) = line_meet(tx, *id, *target)?;
            let t = s.project(x);
            if (0.0..=1.0).contains(&t) {
                return invalid("the object already reaches the target");
            }
            let extended = if t < 0.0 { Segment::new(x, s.b) } else { Segment::new(s.a, x) };
            set_straight(tx, *id, extended)?;
        }
        Command::SetEndpoint { id, end, point, keep_joined } => {
            finite(&[*point])?;
            let s = straight(tx, *id)?;
            let old = if *end == End::A { s.a } else { s.b };
            let moved = |s: Segment, which: End| match which {
                End::A => Segment::new(*point, s.b),
                End::B => Segment::new(s.a, *point),
            };
            let mut joined = Vec::new();
            if *keep_joined && matches!(kind_of(tx, *id)?, EntityKind::Wall { .. }) {
                for e in tx.doc().entities.values() {
                    if let EntityKind::Wall { axis: WallAxis::Line(o), .. } = e.kind
                        && e.id != *id
                    {
                        if o.a.distance(old) <= MIN_LENGTH {
                            joined.push((e.id, moved(o, End::A)));
                        } else if o.b.distance(old) <= MIN_LENGTH {
                            joined.push((e.id, moved(o, End::B)));
                        }
                    }
                }
            }
            set_straight(tx, *id, moved(s, *end))?;
            for (other, segment) in joined {
                set_straight(tx, other, segment)?;
            }
        }
        Command::SetThickness { ids, thickness } => {
            if !(thickness.is_finite() && *thickness > 0.0) {
                return invalid("thickness must be positive");
            }
            for &id in ids {
                if !matches!(kind_of(tx, id)?, EntityKind::Wall { .. }) {
                    return invalid("only walls have a thickness");
                }
                tx.update(id, |e| {
                    if let EntityKind::Wall { thickness: t, .. } = &mut e.kind {
                        *t = *thickness;
                    }
                })?;
            }
        }
        Command::SetDoor { id, hinge, swing, leaves, open_angle_deg } => {
            if !matches!(kind_of(tx, *id)?, EntityKind::Door { .. }) {
                return invalid("select a door");
            }
            if !(1..=2).contains(leaves) || !(1.0..=180.0).contains(open_angle_deg) {
                return invalid("a door has one or two leaves opening up to 180 degrees");
            }
            tx.update(*id, |e| {
                if let EntityKind::Door { door } = &mut e.kind {
                    door.hinge = *hinge;
                    door.swing = if *swing < 0 { -1 } else { 1 };
                    door.leaves = *leaves;
                    door.open_angle_deg = *open_angle_deg;
                }
            })?;
        }
        Command::SetOpeningWidth { id, width } => {
            let Some(h) = kind_of(tx, *id)?.hosted().copied() else { return invalid("select an opening") };
            let Some(host) = h.host else { return invalid("this opening is not attached to a wall") };
            let EntityKind::Wall { axis: WallAxis::Line(s), thickness } = kind_of(tx, host)? else {
                return invalid("this opening is not attached to a straight wall");
            };
            let span = place_span(s, thickness, h.midpoint(), *width, host)?;
            if overlaps(tx, host, Some(*id), &span) {
                return invalid("the opening would overlap another one");
            }
            tx.update(*id, |e| {
                if let Some(h) = e.kind.hosted_mut() {
                    *h = span;
                }
            })?;
        }
        Command::SetOpeningType { id, kind } => {
            let Some(span) = kind_of(tx, *id)?.hosted().copied() else { return invalid("select an opening") };
            let new = opening_kind(*kind, span);
            let layer = new.default_layer().to_string();
            tx.update(*id, |e| {
                e.kind = new;
                e.layer = layer;
                e.review = ReviewState::Confirmed;
            })?;
        }
        Command::SetLabel { id, text } => {
            let text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
            let kind = kind_of(tx, *id)?;
            if !matches!(kind, EntityKind::Room { .. } | EntityKind::Text { .. } | EntityKind::Dimension { .. }) {
                return invalid("this object has no label");
            }
            tx.update(*id, |e| match &mut e.kind {
                EntityKind::Room { label, .. } | EntityKind::Dimension { label, .. } => *label = text,
                EntityKind::Text { content, .. } => *content = text,
                _ => {}
            })?;
        }
        Command::LinesToWalls { ids, thickness } => {
            if !(thickness.is_finite() && *thickness > 0.0) {
                return invalid("thickness must be positive");
            }
            for &id in ids {
                let EntityKind::Line { a, b } = kind_of(tx, id)? else { return invalid("select lines only") };
                let wall = EntityKind::Wall { axis: WallAxis::Line(Segment::new(a, b)), thickness: *thickness };
                let layer = wall.default_layer().to_string();
                tx.update(id, |e| {
                    e.kind = wall;
                    e.layer = layer;
                    e.review = ReviewState::Confirmed;
                })?;
            }
        }
        Command::SetLayer { ids, layer } => {
            for &id in ids {
                tx.update(id, |e| e.layer = layer.clone())?;
            }
        }
        Command::SetReview { ids, state } => {
            for &id in ids {
                tx.update(id, |e| e.review = *state)?;
            }
        }
        Command::SetLayerState { layer, visible, locked } => tx.set_layer_state(layer, *visible, *locked)?,
        Command::Calibrate { p1, p2, distance, unit, replace, kind } => {
            finite(&[*p1, *p2])?;
            let reference = Reference { p1: *p1, p2: *p2, distance_mm: distance * unit.millimetres(), kind: *kind };
            if !reference.is_valid() {
                return invalid("pick two different points and enter a positive distance");
            }
            let mut calibration = if *replace { Calibration::default() } else { tx.doc().calibration.clone() };
            calibration.references.push(reference);
            tx.set_calibration(calibration)?;
        }
        Command::ClearCalibration => tx.set_calibration(Calibration::default())?,
        Command::SetDisplayUnit { unit } => tx.set_display_unit(*unit),
        Command::DecideIssue { key, decision } => tx.set_decision(key, *decision),
    }
    Ok(out)
}

/// Keep openings on their walls after the walls changed.
fn follow_walls(tx: &mut TransactionBuilder) -> Result<(), EditError> {
    let openings: Vec<(EntityId, HostedSpan)> = tx
        .doc()
        .entities
        .values()
        .filter_map(|e| e.kind.hosted().filter(|h| h.host.is_some()).map(|h| (e.id, *h)))
        .collect();
    for (id, span) in openings {
        let Some(host) = span.host else { continue };
        let wall = tx.doc().entity(host).map(|e| e.kind.clone());
        let Some(EntityKind::Wall { axis: WallAxis::Line(s), thickness }) = wall else {
            tx.remove(id)?;
            continue;
        };
        let length = s.length();
        let u0 = (s.project(span.a) * length).clamp(0.0, length);
        let u1 = (s.project(span.b) * length).clamp(0.0, length);
        if (u1 - u0).abs() < MIN_LENGTH {
            tx.remove(id)?;
            continue;
        }
        let dir = s.direction();
        let fitted = HostedSpan { a: s.a + dir * u0, b: s.a + dir * u1, thickness, host: Some(host) };
        let unchanged = fitted.a.distance(span.a) < 1e-9
            && fitted.b.distance(span.b) < 1e-9
            && fitted.thickness == span.thickness;
        if !unchanged {
            tx.update(id, |e| {
                if let Some(h) = e.kind.hosted_mut() {
                    *h = fitted;
                }
            })?;
        }
    }
    Ok(())
}

fn median_thickness(walls: &[WallDraft]) -> f64 {
    let mut t: Vec<f64> = walls.iter().map(|w| w.thickness).collect();
    t.sort_by(f64::total_cmp);
    t.get(t.len() / 2).copied().unwrap_or(10.0)
}

/// Recompute rooms from the walls, keeping identity and label of rooms that
/// still cover the same place. Rooms on a locked layer are left alone.
fn update_rooms(tx: &mut TransactionBuilder) -> Result<(), EditError> {
    if tx.doc().layer(document_model::layers::ROOM).is_some_and(|l| l.locked) {
        return Ok(());
    }
    let walls: Vec<WallDraft> = tx
        .doc()
        .active_entities()
        .filter_map(|e| match e.kind {
            EntityKind::Wall { axis, thickness } => Some(WallDraft { axis, thickness, confidence: 1.0 }),
            _ => None,
        })
        .collect();
    let snap = Tolerances::for_thickness(median_thickness(&walls)).snap;
    let found: Vec<Polygon> = find_rooms(&walls, snap).into_iter().map(|r| r.outline).collect();
    let old: Vec<(EntityId, Polygon)> = tx
        .doc()
        .entities
        .values()
        .filter_map(|e| match &e.kind {
            EntityKind::Room { outline, .. } if e.provenance.method == Method::Derived => {
                Some((e.id, outline.clone()))
            }
            _ => None,
        })
        .collect();
    let mut matched = vec![false; found.len()];
    for (id, outline) in old {
        let same = found.iter().enumerate().position(|(i, new)| {
            !matched[i]
                && (outline.interior_point().is_some_and(|p| new.contains(p))
                    || new.interior_point().is_some_and(|p| outline.contains(p)))
        });
        match same {
            Some(i) => {
                matched[i] = true;
                if found[i] != outline {
                    let new = found[i].clone();
                    tx.update(id, |e| {
                        if let EntityKind::Room { outline, .. } = &mut e.kind {
                            *outline = new;
                        }
                    })?;
                }
            }
            None => tx.remove(id)?,
        }
    }
    for (i, outline) in found.into_iter().enumerate() {
        if !matched[i] {
            let template = document_model::Entity {
                id: EntityId(0),
                layer: document_model::layers::ROOM.into(),
                kind: EntityKind::Room { outline: outline.clone(), label: String::new() },
                provenance: Provenance { method: Method::Derived, source_region: None },
                confidence: None,
                review: ReviewState::Unreviewed,
                user_modified: false,
                revision: 0,
            };
            tx.add_derived(&template, template.kind.clone())?;
        }
    }
    Ok(())
}

/// Run one command atomically.
pub fn run(editor: &mut Editor, command: &Command) -> Result<Outcome, EditError> {
    editor.transact(command.label(), |tx| {
        let outcome = execute(tx, command)?;
        if command.may_change_walls() {
            follow_walls(tx)?;
            update_rooms(tx)?;
        }
        Ok(outcome)
    })
}
