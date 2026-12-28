//! Discontinuities in walls: doors, windows and plain openings.

use document_model::{Hinge, WallAxis};
use geometry_engine::{Point, Segment, Tolerances};
use topology_engine::{WallDraft, collinear_gap, merged_segment};

use crate::PlanEvidence;

#[derive(Clone, Copy, Debug)]
pub(crate) enum OpeningKind {
    Door { hinge: Hinge, swing: i8, leaves: u8, open_angle_deg: f64 },
    Window,
    Plain,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Opening {
    /// Index of the host wall.
    pub wall: usize,
    pub a: Point,
    pub b: Point,
    pub kind: OpeningKind,
    pub confidence: f64,
}

/// Widest discontinuity considered an opening, as a multiple of thickness.
const MAX_WIDTH: f64 = 24.0;
const MIN_WIDTH: f64 = 1.2;

struct DoorMatch {
    kind: OpeningKind,
    confidence: f64,
    arcs: Vec<usize>,
}

/// Look for swing arcs hinged at the jambs of the gap `a`–`b`.
fn find_door(plan: &PlanEvidence, a: Point, b: Point, t: f64) -> Option<DoorMatch> {
    let width = a.distance(b);
    let dir = (b - a).normalized();
    let n = dir.perp();
    let jamb = |p: Point| Segment::new(p - n * (t / 2.0), p + n * (t / 2.0));
    let tolerance = (0.3 * t).max(4.0) + 0.1 * width;

    let candidates = |at: Point, lo: f64, hi: f64| {
        plan.arcs
            .iter()
            .enumerate()
            .filter(|(i, arc)| {
                let ratio = arc.radius / width;
                let along = (arc.mid_point() - a).dot(dir);
                !plan.arc_used[*i]
                    && arc.sweep > 0.7
                    && arc.sweep < 3.4
                    && ratio >= lo
                    && ratio <= hi
                    && jamb(at).distance_to(arc.center) <= tolerance
                    && along > -0.2 * width
                    && along < 1.2 * width
            })
            .map(|(i, arc)| {
                let error =
                    (jamb(at).distance_to(arc.center) / tolerance) + (arc.radius / width - (lo + hi) / 2.0).abs();
                (error, i, *arc)
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
    };
    let swing_of = |p: Point| if dir.cross(p - a) >= 0.0 { 1i8 } else { -1 };
    let angle_of = |sweep: f64| {
        let d = sweep.to_degrees();
        if (60.0..=125.0).contains(&d) { 90.0 } else { d.clamp(30.0, 180.0) }
    };
    let score = |radius: f64, expected: f64, sweep: f64| {
        let fit = 1.0 - ((radius - expected).abs() / expected).min(0.5);
        (fit * (sweep / std::f64::consts::FRAC_PI_2).min(1.0)).clamp(0.0, 1.0)
    };

    // Two half-width leaves take precedence over a single small arc.
    if let (Some((_, i, x)), Some((_, j, y))) = (candidates(a, 0.35, 0.65), candidates(b, 0.35, 0.65))
        && i != j
        && swing_of(x.mid_point()) == swing_of(y.mid_point())
    {
        return Some(DoorMatch {
            kind: OpeningKind::Door {
                hinge: Hinge::A,
                swing: swing_of(x.mid_point()),
                leaves: 2,
                open_angle_deg: angle_of((x.sweep + y.sweep) / 2.0),
            },
            confidence: (score(x.radius, width / 2.0, x.sweep) + score(y.radius, width / 2.0, y.sweep)) / 2.0,
            arcs: vec![i, j],
        });
    }
    let single = [(Hinge::A, candidates(a, 0.7, 1.25)), (Hinge::B, candidates(b, 0.7, 1.25))]
        .into_iter()
        .filter_map(|(h, c)| c.map(|c| (h, c)))
        .min_by(|x, y| x.1.0.total_cmp(&y.1.0));
    single.map(|(hinge, (_, i, arc))| DoorMatch {
        kind: OpeningKind::Door {
            hinge,
            swing: swing_of(arc.mid_point()),
            leaves: 1,
            open_angle_deg: angle_of(arc.sweep),
        },
        confidence: score(arc.radius, width, arc.sweep),
        arcs: vec![i],
    })
}

/// Number of distinct lines running along the gap inside the wall band.
fn glazing_lines(plan: &PlanEvidence, a: Point, b: Point, t: f64) -> usize {
    let dir = (b - a).normalized();
    let n = dir.perp();
    let width = a.distance(b);
    let mut lines = 0;
    let mut inside = false;
    let half = t / 2.0 + 1.5;
    let mut o = -half;
    while o <= half {
        let s = Segment::new(a + dir * (0.08 * width) + n * o, b - dir * (0.08 * width) + n * o);
        let covered = plan.ink_fraction(s) > 0.72;
        if covered && !inside {
            lines += 1;
        }
        inside = covered;
        o += 1.0;
    }
    lines
}

fn classify(plan: &mut PlanEvidence, wall: usize, a: Point, b: Point, t: f64) -> (Opening, bool) {
    if let Some(m) = find_door(plan, a, b, t) {
        for i in m.arcs {
            plan.arc_used[i] = true;
        }
        consume_door_leaves(plan, a, b, t);
        consume_span_lines(plan, a, b, t);
        return (Opening { wall, a, b, kind: m.kind, confidence: m.confidence }, true);
    }
    let lines = glazing_lines(plan, a, b, t);
    if lines >= 2 {
        consume_span_lines(plan, a, b, t);
        let confidence = if lines >= 3 { 0.9 } else { 0.7 };
        return (Opening { wall, a, b, kind: OpeningKind::Window, confidence }, true);
    }
    (Opening { wall, a, b, kind: OpeningKind::Plain, confidence: 0.4 }, false)
}

/// Mark the lines drawn inside an opening (glazing, thresholds) as explained.
fn consume_span_lines(plan: &mut PlanEvidence, a: Point, b: Point, t: f64) {
    let span = Segment::new(a, b);
    for (i, l) in plan.lines.iter().enumerate() {
        let s = l.segment;
        let parallel = span.angle_between(&s) < 0.06
            && span.line_distance(s.midpoint()) <= t / 2.0 + 3.0
            && span.overlap_length(&s) >= 0.6 * s.length();
        // Jamb caps across the wall.
        let cap = s.length() <= t * 1.4 + 3.0
            && (s.midpoint().distance(a) <= t * 0.8 || s.midpoint().distance(b) <= t * 0.8);
        if parallel || cap {
            plan.line_used[i] = true;
        }
    }
}

/// Mark door leaf lines (from the hinge to the open position) as explained.
fn consume_door_leaves(plan: &mut PlanEvidence, a: Point, b: Point, t: f64) {
    let width = a.distance(b);
    for (i, l) in plan.lines.iter().enumerate() {
        let s = l.segment;
        let near_hinge = [s.a, s.b].iter().any(|p| p.distance(a) <= t || p.distance(b) <= t);
        if near_hinge && s.length() <= 1.25 * width && s.angle_between(&Segment::new(a, b)) > 0.4 {
            plan.line_used[i] = true;
        }
    }
}

/// Gaps between two walls on the same line become one wall with an opening.
pub(crate) fn between_collinear_walls(
    plan: &mut PlanEvidence,
    walls: &mut Vec<WallDraft>,
    tol: &Tolerances,
) -> Vec<Opening> {
    let mut slots: Vec<Option<WallDraft>> = walls.drain(..).map(Some).collect();
    let mut openings: Vec<Opening> = Vec::new();
    // Nearest neighbours first, so that chains of openings resolve in order.
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for i in 0..slots.len() {
        for j in i + 1..slots.len() {
            if let (Some(a), Some(b)) = (slots[i], slots[j])
                && let Some(gap) = collinear_gap(&a, &b, tol)
                && gap > 0.0
                && gap <= MAX_WIDTH * a.thickness.max(b.thickness)
            {
                pairs.push((gap, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut owner: Vec<usize> = (0..slots.len()).collect();
    for (_, i, j) in pairs {
        let (i, j) = (owner[i], owner[j]);
        if i == j {
            continue;
        }
        let (Some(a), Some(b)) = (slots[i], slots[j]) else { continue };
        let Some(gap) = collinear_gap(&a, &b, tol) else { continue };
        let t = a.thickness.max(b.thickness);
        if gap <= 0.0 || gap > MAX_WIDTH * t {
            continue;
        }
        let (WallAxis::Line(s), WallAxis::Line(o)) = (a.axis, b.axis) else { continue };
        let merged = merged_segment(&s, &o);
        let ends = [(s.a, o.a), (s.a, o.b), (s.b, o.a), (s.b, o.b)];
        let Some((p, q)) = ends.into_iter().min_by(|x, y| x.0.distance(x.1).total_cmp(&y.0.distance(y.1))) else {
            continue;
        };
        let pa = merged.point_at(merged.project(p));
        let pb = merged.point_at(merged.project(q));
        // Keep a→b aligned with the host axis.
        let (pa, pb) = if merged.project(pa) <= merged.project(pb) { (pa, pb) } else { (pb, pa) };
        if pa.distance(pb) < MIN_WIDTH * t {
            continue;
        }
        // Another wall passing through the gap means these are separate walls.
        let span = Segment::new(pa.lerp(pb, 0.03), pa.lerp(pb, 0.97));
        let crossed = slots.iter().enumerate().any(|(k, w)| {
            k != i
                && k != j
                && w.is_some_and(|w| matches!(w.axis, WallAxis::Line(c) if c.intersection(&span).is_some()))
        });
        if crossed || plan.solid_fraction(span) > 0.5 {
            continue;
        }
        let (opening, evidenced) = classify(plan, i, pa, pb, t);
        // Without door or window evidence only moderate widths are credible.
        if !evidenced && pa.distance(pb) > 14.0 * t {
            continue;
        }
        let (la, lb) = (s.length(), o.length());
        slots[i] = Some(WallDraft {
            axis: WallAxis::Line(merged),
            thickness: (a.thickness * la + b.thickness * lb) / (la + lb),
            confidence: (a.confidence * la + b.confidence * lb) / (la + lb),
        });
        slots[j] = None;
        for x in owner.iter_mut().filter(|x| **x == j) {
            *x = i;
        }
        for x in openings.iter_mut().filter(|x| x.wall == j) {
            x.wall = i;
        }
        openings.push(opening);
    }
    let mut remap = vec![usize::MAX; slots.len()];
    for (i, w) in slots.into_iter().enumerate() {
        if let Some(w) = w {
            remap[i] = walls.len();
            walls.push(w);
        }
    }
    for o in &mut openings {
        o.wall = remap[o.wall];
    }
    openings
}

/// Distance along the ray from `p` to the face of the first crossing wall.
fn cast_to_wall(walls: &[WallDraft], skip: usize, p: Point, dir: Point, max: f64) -> Option<(f64, usize)> {
    let ray = Segment::new(p, p + dir * max);
    let mut best: Option<(f64, usize)> = None;
    for (j, w) in walls.iter().enumerate() {
        if j == skip {
            continue;
        }
        let outline = w.axis.footprint(w.thickness).outer;
        for k in 0..outline.len() {
            let edge = Segment::new(outline[k], outline[(k + 1) % outline.len()]);
            if edge.angle_between(&ray) < 0.35 {
                continue;
            }
            if let Some(x) = ray.intersection(&edge) {
                let d = x.distance(p);
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, j));
                }
            }
        }
    }
    best
}

/// Openings whose far jamb is the face of a perpendicular wall.
pub(crate) fn against_crossing_walls(
    plan: &mut PlanEvidence,
    walls: &mut [WallDraft],
    tol: &Tolerances,
) -> Vec<Opening> {
    let mut openings = Vec::new();
    for i in 0..walls.len() {
        for at_start in [true, false] {
            let WallAxis::Line(s) = walls[i].axis else { continue };
            let t = walls[i].thickness;
            let (end, other) = if at_start { (s.a, s.b) } else { (s.b, s.a) };
            let connected = walls
                .iter()
                .enumerate()
                .any(|(j, w)| j != i && w.axis.distance_to(end) <= w.thickness / 2.0 + tol.snap);
            if connected {
                continue;
            }
            let dir = (end - other).normalized();
            let Some((d, hit)) = cast_to_wall(walls, i, end, dir, MAX_WIDTH * t) else { continue };
            if d < MIN_WIDTH * t {
                continue;
            }
            let far = end + dir * d;
            // Order the jambs along the host axis direction.
            let (a, b) = if at_start { (far, end) } else { (end, far) };
            if plan.solid_fraction(Segment::new(a.lerp(b, 0.05), a.lerp(b, 0.95))) > 0.4 {
                continue;
            }
            let (opening, evidenced) = classify(plan, i, a, b, t);
            if !evidenced {
                continue;
            }
            let WallAxis::Line(target) = walls[hit].axis else { continue };
            let Some(x) = Segment::new(other, end).line_intersection(&target) else { continue };
            walls[i].axis =
                WallAxis::Line(if at_start { Segment::new(x.point, s.b) } else { Segment::new(s.a, x.point) });
            openings.push(opening);
        }
    }
    openings
}
