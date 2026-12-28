use geometry_engine::{Arc, BBox, Point, Polygon, Segment};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntityId(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// Extracted from native PDF paths.
    VectorPdf,
    /// Classical computer vision on pixels.
    RasterCv,
    /// Machine-learning model.
    Model,
    /// Drawn or inserted by the user.
    #[default]
    Manual,
    /// Computed from other entities (for example rooms).
    Derived,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    pub method: Method,
    /// Bounding box of the supporting evidence, in working-image pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_region: Option<BBox>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    #[default]
    Unreviewed,
    Confirmed,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WallAxis {
    Line(Segment),
    Arc(Arc),
}

impl WallAxis {
    pub fn length(&self) -> f64 {
        match self {
            WallAxis::Line(s) => s.length(),
            WallAxis::Arc(a) => a.length(),
        }
    }

    pub fn start(&self) -> Point {
        match self {
            WallAxis::Line(s) => s.a,
            WallAxis::Arc(a) => a.start_point(),
        }
    }

    pub fn end(&self) -> Point {
        match self {
            WallAxis::Line(s) => s.b,
            WallAxis::Arc(a) => a.end_point(),
        }
    }

    pub fn distance_to(&self, p: Point) -> f64 {
        match self {
            WallAxis::Line(s) => s.distance_to(p),
            WallAxis::Arc(a) => a.distance_to(p),
        }
    }

    pub fn polyline(&self, max_error: f64) -> Vec<Point> {
        match self {
            WallAxis::Line(s) => vec![s.a, s.b],
            WallAxis::Arc(a) => a.tessellate(max_error),
        }
    }

    /// Closed outline of the wall with square-cut ends.
    pub fn footprint(&self, thickness: f64) -> Polygon {
        let h = thickness / 2.0;
        match self {
            WallAxis::Line(s) => {
                let n = s.direction().perp() * h;
                Polygon::simple(vec![s.a - n, s.b - n, s.b + n, s.a + n])
            }
            WallAxis::Arc(a) => {
                let outer = Arc { radius: a.radius + h, ..*a };
                let inner = Arc { radius: (a.radius - h).max(1e-3), ..*a };
                let max_error = (thickness * 0.02).max(0.05);
                let mut ring = outer.tessellate(max_error);
                ring.extend(inner.tessellate(max_error).into_iter().rev());
                Polygon::simple(ring)
            }
        }
    }
}

/// An element that interrupts a wall: `a` and `b` lie on the host axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HostedSpan {
    pub a: Point,
    pub b: Point,
    /// Thickness of the host at this span.
    pub thickness: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<EntityId>,
}

impl HostedSpan {
    pub fn segment(&self) -> Segment {
        Segment::new(self.a, self.b)
    }

    pub fn width(&self) -> f64 {
        self.a.distance(self.b)
    }

    pub fn midpoint(&self) -> Point {
        self.a.midpoint(self.b)
    }

    /// Rectangle removed from the host wall. Slightly deeper than the wall so
    /// that boolean subtraction leaves no slivers.
    pub fn cut_polygon(&self) -> Polygon {
        let n = self.segment().direction().perp() * (self.thickness * 0.55);
        Polygon::simple(vec![self.a - n, self.b - n, self.b + n, self.a + n])
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hinge {
    #[default]
    A,
    B,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Door {
    #[serde(flatten)]
    pub span: HostedSpan,
    pub hinge: Hinge,
    /// `+1`: opens to the left of a→b in plan coordinates, `−1`: to the right.
    pub swing: i8,
    /// 1 for a single door, 2 for a double door.
    pub leaves: u8,
    pub open_angle_deg: f64,
}

impl Door {
    /// Leaf lines and swing arcs, one pair per leaf.
    pub fn leaf_geometry(&self) -> Vec<(Segment, Arc)> {
        let dir = self.span.segment().direction();
        let side = f64::from(if self.swing < 0 { -1 } else { 1 });
        let leaves = self.leaves.clamp(1, 2);
        let leaf_width = self.span.width() / f64::from(leaves);
        let hinges: Vec<(Point, Point)> = if leaves == 2 {
            vec![(self.span.a, dir), (self.span.b, -dir)]
        } else if self.hinge == Hinge::A {
            vec![(self.span.a, dir)]
        } else {
            vec![(self.span.b, -dir)]
        };
        let open = self.open_angle_deg.clamp(1.0, 180.0).to_radians();
        hinges
            .into_iter()
            .map(|(hinge, along)| {
                let closed = along.angle();
                // Turning toward the swing side: CCW when that side is left of `along`.
                let normal = dir.perp() * side;
                let ccw = along.cross(normal) > 0.0;
                let tip_angle = if ccw { closed + open } else { closed - open };
                let tip = hinge + Point::from_angle(tip_angle) * leaf_width;
                let start = if ccw { closed } else { tip_angle };
                (Segment::new(hinge, tip), Arc::new(hinge, leaf_width, start, open))
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum ColumnShape {
    Polygon { points: Vec<Point> },
    Round { center: Point, radius: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EntityKind {
    Line { a: Point, b: Point },
    Polyline { points: Vec<Point>, closed: bool },
    Arc { arc: Arc },
    Circle { center: Point, radius: f64 },
    Wall { axis: WallAxis, thickness: f64 },
    Opening { span: HostedSpan },
    Door { door: Door },
    Window { span: HostedSpan },
    Column { column: ColumnShape },
    Room { outline: Polygon, label: String },
    Stair { treads: Vec<Segment> },
    Text { anchor: Point, height: f64, rotation_deg: f64, content: String },
    Dimension { p1: Point, p2: Point, offset: f64, stated_mm: Option<f64>, label: String },
    Unknown { points: Vec<Point>, closed: bool },
}

impl EntityKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            EntityKind::Line { .. } => "line",
            EntityKind::Polyline { .. } => "polyline",
            EntityKind::Arc { .. } => "arc",
            EntityKind::Circle { .. } => "circle",
            EntityKind::Wall { .. } => "wall",
            EntityKind::Opening { .. } => "opening",
            EntityKind::Door { .. } => "door",
            EntityKind::Window { .. } => "window",
            EntityKind::Column { .. } => "column",
            EntityKind::Room { .. } => "room",
            EntityKind::Stair { .. } => "stair",
            EntityKind::Text { .. } => "text",
            EntityKind::Dimension { .. } => "dimension",
            EntityKind::Unknown { .. } => "unknown",
        }
    }

    pub fn default_layer(&self) -> &'static str {
        use crate::layers as l;
        match self {
            EntityKind::Wall { .. } => l::WALL,
            EntityKind::Opening { .. } => l::WALL,
            EntityKind::Door { .. } => l::DOOR,
            EntityKind::Window { .. } => l::WINDOW,
            EntityKind::Column { .. } => l::COLUMN,
            EntityKind::Stair { .. } => l::STAIR,
            EntityKind::Room { .. } => l::ROOM,
            EntityKind::Text { .. } => l::TEXT,
            EntityKind::Dimension { .. } => l::DIMS,
            _ => l::UNCLASSIFIED,
        }
    }

    /// The hosted span of a door, window or opening.
    pub fn hosted(&self) -> Option<&HostedSpan> {
        match self {
            EntityKind::Opening { span } | EntityKind::Window { span } => Some(span),
            EntityKind::Door { door } => Some(&door.span),
            _ => None,
        }
    }

    pub fn hosted_mut(&mut self) -> Option<&mut HostedSpan> {
        match self {
            EntityKind::Opening { span } | EntityKind::Window { span } => Some(span),
            EntityKind::Door { door } => Some(&mut door.span),
            _ => None,
        }
    }

    pub fn bbox(&self) -> BBox {
        match self {
            EntityKind::Line { a, b } => BBox::from_points([*a, *b]),
            EntityKind::Polyline { points, .. } | EntityKind::Unknown { points, .. } => {
                BBox::from_points(points.iter().copied())
            }
            EntityKind::Arc { arc } => BBox::from_points(arc.tessellate(0.25)),
            EntityKind::Circle { center, radius } => BBox::from_points([*center]).expanded(*radius),
            EntityKind::Wall { axis, thickness } => axis.footprint(*thickness).bbox(),
            EntityKind::Opening { span } | EntityKind::Window { span } => span.cut_polygon().bbox(),
            EntityKind::Door { door } => {
                let mut b = door.span.cut_polygon().bbox();
                for (leaf, arc) in door.leaf_geometry() {
                    b.include(leaf.b);
                    b.union(BBox::from_points(arc.tessellate(0.5)));
                }
                b
            }
            EntityKind::Column { column } => match column {
                ColumnShape::Polygon { points } => BBox::from_points(points.iter().copied()),
                ColumnShape::Round { center, radius } => BBox::from_points([*center]).expanded(*radius),
            },
            EntityKind::Room { outline, .. } => outline.bbox(),
            EntityKind::Stair { treads } => BBox::from_points(treads.iter().flat_map(|t| [t.a, t.b])),
            EntityKind::Text { anchor, height, content, .. } => {
                let w = *height * 0.6 * content.chars().count() as f64;
                BBox::from_points([*anchor, *anchor + Point::new(w, *height)])
            }
            EntityKind::Dimension { p1, p2, offset, .. } => {
                let n = (*p2 - *p1).normalized().perp() * *offset;
                BBox::from_points([*p1, *p2, *p1 + n, *p2 + n])
            }
        }
    }

    /// Apply a similarity transform (translation / rotation) to every point.
    pub fn map_points(&mut self, f: &dyn Fn(Point) -> Point, rotation: f64) {
        let arc_map = |a: &mut Arc| {
            a.center = f(a.center);
            a.start = geometry_engine::normalize_angle(a.start + rotation);
        };
        let seg = |s: &mut Segment| {
            s.a = f(s.a);
            s.b = f(s.b);
        };
        let span = |s: &mut HostedSpan| {
            s.a = f(s.a);
            s.b = f(s.b);
        };
        let all = |v: &mut Vec<Point>| v.iter_mut().for_each(|p| *p = f(*p));
        match self {
            EntityKind::Line { a, b } => {
                *a = f(*a);
                *b = f(*b);
            }
            EntityKind::Polyline { points, .. } | EntityKind::Unknown { points, .. } => all(points),
            EntityKind::Arc { arc } => arc_map(arc),
            EntityKind::Circle { center, .. } => *center = f(*center),
            EntityKind::Wall { axis, .. } => match axis {
                WallAxis::Line(s) => seg(s),
                WallAxis::Arc(a) => arc_map(a),
            },
            EntityKind::Opening { span: s } | EntityKind::Window { span: s } => span(s),
            EntityKind::Door { door } => span(&mut door.span),
            EntityKind::Column { column } => match column {
                ColumnShape::Polygon { points } => all(points),
                ColumnShape::Round { center, .. } => *center = f(*center),
            },
            EntityKind::Room { outline, .. } => {
                all(&mut outline.outer);
                outline.holes.iter_mut().for_each(all);
            }
            EntityKind::Stair { treads } => treads.iter_mut().for_each(seg),
            EntityKind::Text { anchor, rotation_deg, .. } => {
                *anchor = f(*anchor);
                *rotation_deg += rotation.to_degrees();
            }
            EntityKind::Dimension { p1, p2, .. } => {
                *p1 = f(*p1);
                *p2 = f(*p2);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: EntityId,
    pub layer: String,
    #[serde(flatten)]
    pub kind: EntityKind,
    #[serde(default)]
    pub provenance: Provenance,
    /// Heuristic evidence score in [0, 1]; not a probability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    #[serde(default)]
    pub review: ReviewState,
    #[serde(default)]
    pub user_modified: bool,
    #[serde(default)]
    pub revision: u32,
}
