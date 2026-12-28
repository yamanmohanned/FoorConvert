//! The display list: rendering primitives derived from semantic entities.

use document_model::geom::{Arc, BBox, Point, Polygon};
use document_model::{ColumnShape, Document, Entity, EntityKind, ReviewState, Unit, WallAxis, layers};
use serde::{Deserialize, Serialize};
use topology_engine::{WallDraft, wall_bodies};

use crate::ExportReport;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Shape {
    Line {
        a: Point,
        b: Point,
    },
    Polyline {
        points: Vec<Point>,
        closed: bool,
    },
    Arc {
        center: Point,
        radius: f64,
        start: f64,
        sweep: f64,
    },
    Circle {
        center: Point,
        radius: f64,
    },
    /// `anchor` is the centre of the baseline when `centered`.
    Text {
        anchor: Point,
        height: f64,
        rotation: f64,
        content: String,
        centered: bool,
    },
    /// A door leaf and swing, exported as a block reference.
    Door {
        hinge: Point,
        width: f64,
        angle: f64,
        mirrored: bool,
        open_deg: f64,
    },
    Dimension {
        p1: Point,
        p2: Point,
        offset: f64,
        label: String,
        text_height: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub layer: String,
    pub shape: Shape,
    /// Originating entity; `None` for geometry derived from several walls.
    pub source: Option<u64>,
    /// Metadata written alongside CAD entities.
    pub meta: Option<String>,
}

/// Items in export units.
#[derive(Clone, Debug, Default)]
pub struct Drawing {
    pub shapes: Vec<Item>,
    /// `None` when the source is uncalibrated: coordinates are source pixels.
    pub unit: Option<Unit>,
    pub layer_colors: Vec<(String, u8)>,
}

/// A list of items (alias used by the desktop view).
pub type Shapes = Vec<Item>;

impl Drawing {
    pub fn bbox(&self) -> BBox {
        let mut b = BBox::empty();
        for item in &self.shapes {
            match &item.shape {
                Shape::Line { a, b: c } => {
                    b.include(*a);
                    b.include(*c);
                }
                Shape::Polyline { points, .. } => points.iter().for_each(|&p| b.include(p)),
                Shape::Arc { center, radius, start, sweep } => Arc::new(*center, *radius, *start, *sweep)
                    .tessellate(radius * 0.01)
                    .iter()
                    .for_each(|&p| b.include(p)),
                Shape::Circle { center, radius } => b.union(BBox::from_points([*center]).expanded(*radius)),
                Shape::Text { anchor, height, content, .. } => {
                    let w = height * 0.6 * content.chars().count() as f64;
                    b.include(*anchor - Point::new(w / 2.0, 0.0));
                    b.include(*anchor + Point::new(w / 2.0, *height));
                }
                Shape::Door { hinge, width, .. } => b.union(BBox::from_points([*hinge]).expanded(*width)),
                Shape::Dimension { p1, p2, offset, text_height, .. } => {
                    let n = (*p2 - *p1).normalized().perp() * (*offset + text_height * 1.5);
                    [*p1, *p2, *p1 + n, *p2 + n].iter().for_each(|&p| b.include(p));
                }
            }
        }
        b
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportOptions {
    /// Unit of the written coordinates; ignored when uncalibrated.
    pub unit: Option<Unit>,
    pub include_rooms: bool,
    pub include_wall_centerlines: bool,
    pub include_dimensions: bool,
    pub include_unclassified: bool,
    pub include_unreviewed: bool,
    /// Skip layers hidden in the workspace.
    pub visible_layers_only: bool,
    pub png_width: u32,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            unit: None,
            include_rooms: true,
            include_wall_centerlines: true,
            include_dimensions: true,
            include_unclassified: true,
            include_unreviewed: true,
            visible_layers_only: false,
            png_width: 2400,
        }
    }
}

/// The wall entities of a document as topology input, with their ids.
pub fn wall_drafts<'a>(entities: impl Iterator<Item = &'a Entity>) -> (Vec<WallDraft>, Vec<u64>) {
    entities
        .filter_map(|e| match e.kind {
            EntityKind::Wall { axis, thickness } => {
                Some((WallDraft { axis, thickness, confidence: e.confidence.unwrap_or(1.0) }, e.id.0))
            }
            _ => None,
        })
        .unzip()
}

fn room_area_label(area_units: f64, mm_per_unit: Option<f64>) -> Option<String> {
    mm_per_unit.map(|k| format!("{:.2} m²", area_units * k * k / 1e6))
}

/// Primitives of a single entity in plan units. Walls yield their axis and
/// outline; the joined wall boundary is computed separately.
pub fn entity_shapes(e: &Entity, mm_per_unit: Option<f64>, text_height: f64) -> Vec<(String, Shape)> {
    let mut out = Vec::new();
    let layer = e.layer.clone();
    let mut push = |shape: Shape| out.push((layer.clone(), shape));
    match &e.kind {
        EntityKind::Line { a, b } => push(Shape::Line { a: *a, b: *b }),
        EntityKind::Polyline { points, closed } | EntityKind::Unknown { points, closed } => {
            push(Shape::Polyline { points: points.clone(), closed: *closed })
        }
        EntityKind::Arc { arc } => {
            push(Shape::Arc { center: arc.center, radius: arc.radius, start: arc.start, sweep: arc.sweep })
        }
        EntityKind::Circle { center, radius } => push(Shape::Circle { center: *center, radius: *radius }),
        EntityKind::Wall { axis, .. } => {
            let shape = match axis {
                WallAxis::Line(s) => Shape::Line { a: s.a, b: s.b },
                WallAxis::Arc(a) => Shape::Arc { center: a.center, radius: a.radius, start: a.start, sweep: a.sweep },
            };
            out.push((layers::WALL_CENTER.to_string(), shape));
        }
        // An opening is the absence of wall; nothing is drawn for it.
        EntityKind::Opening { .. } => {}
        EntityKind::Door { door } => {
            let dir = door.span.segment().direction();
            let side = f64::from(if door.swing < 0 { -1 } else { 1 });
            for (leaf, _) in door.leaf_geometry() {
                let closed = if leaf.a.distance(door.span.a) < leaf.a.distance(door.span.b) { dir } else { -dir };
                push(Shape::Door {
                    hinge: leaf.a,
                    width: leaf.length(),
                    angle: closed.angle(),
                    // Mirrored when the swing is clockwise from the closed leaf.
                    mirrored: closed.cross(dir.perp() * side) < 0.0,
                    open_deg: door.open_angle_deg,
                });
            }
        }
        EntityKind::Window { span } => {
            let n = span.segment().direction().perp() * (span.thickness / 2.0);
            for offset in [-1.0, 0.0, 1.0] {
                push(Shape::Line { a: span.a + n * offset, b: span.b + n * offset });
            }
        }
        EntityKind::Column { column } => match column {
            ColumnShape::Polygon { points } => push(Shape::Polyline { points: points.clone(), closed: true }),
            ColumnShape::Round { center, radius } => push(Shape::Circle { center: *center, radius: *radius }),
        },
        EntityKind::Room { outline, label } => {
            push(Shape::Polyline { points: outline.outer.clone(), closed: true });
            for h in &outline.holes {
                push(Shape::Polyline { points: h.clone(), closed: true });
            }
            if let Some(at) = outline.interior_point() {
                let mut line = |content: String, dy: f64| {
                    out.push((
                        layers::TEXT.to_string(),
                        Shape::Text {
                            anchor: at + Point::new(0.0, dy),
                            height: text_height,
                            rotation: 0.0,
                            content,
                            centered: true,
                        },
                    ));
                };
                if !label.is_empty() {
                    line(label.clone(), text_height * 0.4);
                }
                if let Some(area) = room_area_label(outline.area(), mm_per_unit) {
                    line(area, -text_height * 1.2);
                }
            }
        }
        EntityKind::Stair { treads } => {
            for t in treads {
                push(Shape::Line { a: t.a, b: t.b });
            }
        }
        EntityKind::Text { anchor, height, rotation_deg, content } => push(Shape::Text {
            anchor: *anchor,
            height: *height,
            rotation: rotation_deg.to_radians(),
            content: content.clone(),
            centered: false,
        }),
        EntityKind::Dimension { p1, p2, offset, stated_mm, label } => {
            let label = if !label.is_empty() {
                label.clone()
            } else if let Some(v) = stated_mm {
                format!("{v:.0}")
            } else if let Some(k) = mm_per_unit {
                format!("{:.0}", p1.distance(*p2) * k)
            } else {
                "uncalibrated".into()
            };
            push(Shape::Dimension { p1: *p1, p2: *p2, offset: *offset, label, text_height });
        }
    }
    out
}

fn scale_shape(shape: &mut Shape, k: f64) {
    let p = |q: &mut Point| *q = *q * k;
    match shape {
        Shape::Line { a, b } => {
            p(a);
            p(b);
        }
        Shape::Polyline { points, .. } => points.iter_mut().for_each(p),
        Shape::Arc { center, radius, .. } | Shape::Circle { center, radius } => {
            p(center);
            *radius *= k;
        }
        Shape::Text { anchor, height, .. } => {
            p(anchor);
            *height *= k;
        }
        Shape::Door { hinge, width, .. } => {
            p(hinge);
            *width *= k;
        }
        Shape::Dimension { p1, p2, offset, text_height, .. } => {
            p(p1);
            p(p2);
            *offset *= k;
            *text_height *= k;
        }
    }
}

fn meta(e: &Entity) -> String {
    let review = match e.review {
        ReviewState::Unreviewed => "unreviewed",
        ReviewState::Confirmed => "confirmed",
        ReviewState::Rejected => "rejected",
    };
    let confidence = e.confidence.map_or_else(|| "n/a".into(), |c| format!("{c:.2}"));
    format!("id={};kind={};confidence={confidence};review={review}", e.id.0, e.kind.type_name())
}

/// Build the drawing in export units.
pub fn build_drawing(doc: &Document, options: &ExportOptions) -> (Drawing, ExportReport) {
    let mm_per_unit = doc.calibration.mm_per_unit();
    let unit = mm_per_unit.map(|_| options.unit.unwrap_or(doc.display_unit));
    let scale = match (mm_per_unit, unit) {
        (Some(k), Some(u)) => k / u.millimetres(),
        _ => 1.0,
    };
    let text_height = doc.recognition.wall_thickness.map_or(12.0, |t| (t * 0.9).clamp(8.0, 40.0));
    let mut report = ExportReport {
        unit: unit.map_or_else(|| "source pixels (uncalibrated)".into(), |u| u.symbol().into()),
        ..Default::default()
    };
    if unit.is_none() {
        report.warnings.push(
            "The drawing is not calibrated: coordinates are source pixels and have no real-world scale.".into(),
        );
    } else if doc.calibration.status() == document_model::CalibrationStatus::Inconsistent {
        report.warnings.push("Calibration references disagree by more than 1 %.".into());
    }

    let hidden = |layer: &str| options.visible_layers_only && doc.layer(layer).is_some_and(|l| !l.visible);
    let mut rejected = 0;
    let mut filtered = 0;
    let selected: Vec<&Entity> = doc
        .entities
        .values()
        .filter(|e| {
            if e.review == ReviewState::Rejected {
                rejected += 1;
                return false;
            }
            let wanted = !hidden(&e.layer)
                && (options.include_unreviewed || e.review == ReviewState::Confirmed)
                && match e.kind {
                    EntityKind::Room { .. } => options.include_rooms,
                    EntityKind::Dimension { .. } => options.include_dimensions,
                    _ => options.include_unclassified || e.layer != layers::UNCLASSIFIED,
                };
            filtered += usize::from(!wanted);
            wanted
        })
        .collect();

    let mut shapes = Vec::new();
    // Joined wall faces, with every hosted opening cut out.
    let (walls, _) = wall_drafts(selected.iter().copied().filter(|e| e.layer == layers::WALL));
    let cuts: Vec<Polygon> = selected.iter().filter_map(|e| e.kind.hosted()).map(|s| s.cut_polygon()).collect();
    let snap = doc.recognition.wall_thickness.map_or(1.0, |t| 0.1 * t).max(0.5);
    for body in wall_bodies(&walls, &cuts, snap) {
        for ring in std::iter::once(body.outer).chain(body.holes) {
            shapes.push(Item {
                layer: layers::WALL.into(),
                shape: Shape::Polyline { points: ring, closed: true },
                source: None,
                meta: None,
            });
        }
    }
    let mut openings = 0;
    for e in &selected {
        if matches!(e.kind, EntityKind::Opening { .. }) {
            openings += 1;
        }
        let mut first = true;
        for (layer, shape) in entity_shapes(e, mm_per_unit, text_height) {
            if layer == layers::WALL_CENTER && !options.include_wall_centerlines {
                continue;
            }
            if hidden(&layer) {
                continue;
            }
            shapes.push(Item { layer, shape, source: Some(e.id.0), meta: first.then(|| meta(e)) });
            first = false;
        }
    }
    for item in &mut shapes {
        scale_shape(&mut item.shape, scale);
    }

    report.entities_exported = selected.len();
    report.entities_skipped = rejected + filtered;
    if rejected > 0 {
        report.warnings.push(format!("{rejected} entities you rejected were not exported."));
    }
    if filtered > 0 {
        report.warnings.push(format!("{filtered} entities were excluded by the export settings."));
    }
    if openings > 0 {
        report.warnings.push(format!("{openings} plain openings appear as gaps in the wall outline."));
    }
    let unresolved = selected.iter().filter(|e| e.layer == layers::UNCLASSIFIED).count();
    if unresolved > 0 {
        report.warnings.push(format!("{unresolved} unclassified entities are on layer {}.", layers::UNCLASSIFIED));
    }
    let layer_colors = doc.layers.iter().map(|l| (l.name.clone(), l.aci)).collect();
    (Drawing { shapes, unit, layer_colors }, report)
}
