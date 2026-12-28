use document_model::WallAxis;
use geometry_engine::{Arc, Point, Segment, Tolerances, normalize_angle};

use crate::WallDraft;

#[derive(Clone, Copy, Debug, Default)]
pub struct JunctionReport {
    pub extended: usize,
    pub trimmed: usize,
    /// Largest distance any end was moved, plan units.
    pub max_move: f64,
}

/// Points where the line through `s` meets the circle of `arc`.
fn line_circle(s: &Segment, arc: &Arc) -> Vec<Point> {
    let d = s.direction();
    let f = s.a + d * (arc.center - s.a).dot(d);
    let h2 = arc.radius * arc.radius - f.distance(arc.center).powi(2);
    if h2 < 0.0 {
        // Nearly tangent ends still join at the closest point.
        return if h2 > -0.1 * arc.radius * arc.radius { vec![f] } else { Vec::new() };
    }
    let h = h2.sqrt();
    vec![f - d * h, f + d * h]
}

/// Where the end `p` of wall `i` should move to meet another wall.
fn target(walls: &[WallDraft], i: usize, p: Point, tol: &Tolerances) -> Option<Point> {
    let me = &walls[i];
    let mut best: Option<(f64, Point)> = None;
    for (j, other) in walls.iter().enumerate() {
        if i == j {
            continue;
        }
        let reach = tol.junction_reach(me.thickness, other.thickness);
        let candidates: Vec<Point> = match (me.axis, other.axis) {
            (WallAxis::Line(s), WallAxis::Line(o)) => {
                if s.angle_between(&o) < 20f64.to_radians() {
                    continue;
                }
                s.line_intersection(&o).map(|x| x.point).into_iter().collect()
            }
            (WallAxis::Line(s), WallAxis::Arc(a)) => line_circle(&s, &a),
            (WallAxis::Arc(a), WallAxis::Line(o)) => line_circle(&o, &a),
            (WallAxis::Arc(_), WallAxis::Arc(b)) => {
                // Arcs continue each other at coincident ends.
                vec![b.start_point(), b.end_point()]
            }
        };
        for x in candidates {
            let d = x.distance(p);
            // The meeting point must be on (or very near) the other wall.
            if d <= reach && other.axis.distance_to(x) <= reach && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, x));
            }
        }
    }
    best.map(|(_, x)| x)
}

fn move_end(axis: &mut WallAxis, start: bool, to: Point) -> bool {
    match axis {
        WallAxis::Line(s) => {
            let new = if start { Segment::new(to, s.b) } else { Segment::new(s.a, to) };
            if new.length() < 1e-6 || new.direction().dot(s.direction()) < 0.9 {
                return false;
            }
            *s = new;
        }
        WallAxis::Arc(a) => {
            let angle = (to - a.center).angle();
            let end = a.start + a.sweep;
            if start {
                let mut delta = normalize_angle(a.start - angle);
                if delta > std::f64::consts::PI {
                    delta -= std::f64::consts::TAU;
                }
                *a = Arc::new(a.center, a.radius, angle, a.sweep + delta);
            } else {
                let mut delta = normalize_angle(angle - end);
                if delta > std::f64::consts::PI {
                    delta -= std::f64::consts::TAU;
                }
                *a = Arc::new(a.center, a.radius, a.start, a.sweep + delta);
            }
        }
    }
    true
}

/// Extend or trim wall ends so that corners and tees share a point.
pub fn snap_junctions(walls: &mut [WallDraft], tol: &Tolerances) -> JunctionReport {
    let mut report = JunctionReport::default();
    // Two passes: an end may only reach its partner after the partner moved.
    for _ in 0..2 {
        for i in 0..walls.len() {
            for start in [true, false] {
                let p = if start { walls[i].axis.start() } else { walls[i].axis.end() };
                let Some(x) = target(walls, i, p, tol) else { continue };
                let moved = x.distance(p);
                if moved <= tol.point_eps {
                    continue;
                }
                let before = walls[i].axis.length();
                if move_end(&mut walls[i].axis, start, x) {
                    if walls[i].axis.length() >= before {
                        report.extended += 1;
                    } else {
                        report.trimmed += 1;
                    }
                    report.max_move = report.max_move.max(moved);
                }
            }
        }
    }
    report
}
