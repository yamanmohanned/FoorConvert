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
    // Arcs are often cut short by labels or by the leaf, so the drawn leaf is
    // preferred and a quarter swing assumed otherwise.
    let angle_of = |sweep: f64| {
        let d = sweep.to_degrees();
        if (40.0..=125.0).contains(&d) { 90.0 } else { d.clamp(30.0, 180.0) }
    };
    let leaf_angle = |hinge: Point, closed: Point, radius: f64| {
        plan.lines
            .iter()
            .filter_map(|l| {
                let s = l.segment;
                let (near, tip) = if s.a.distance(hinge) <= s.b.distance(hinge) { (s.a, s.b) } else { (s.b, s.a) };
                let reach = tip.distance(hinge);
                let attached = near.distance(hinge) <= t && s.length() >= 0.7 * radius && reach <= 1.2 * radius;
                let angle = closed.dot((tip - hinge).normalized()).clamp(-1.0, 1.0).acos().to_degrees();
                (attached && angle > 30.0).then_some(((reach - radius).abs(), angle))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, angle)| if (angle - 90.0).abs() <= 12.0 { 90.0 } else { angle })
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
            open_angle_deg: match hinge {
                Hinge::A => leaf_angle(a, dir, arc.radius),
                Hinge::B => leaf_angle(b, -dir, arc.radius),
            }
            .unwrap_or_else(|| angle_of(arc.sweep)),
        },
        confidence: score(arc.radius, width, arc.sweep),
        arcs: vec![i],
    })
}

/// Fraction of a quarter circle from the closed position (`hinge` towards
/// `closed`) that is drawn, for the best radius near `radius`.
fn swing_support(plan: &PlanEvidence, hinge: Point, closed: Point, side: Point, radius: f64) -> (f64, f64) {
    let near = |p: Point| {
        [(0.0, 0.0), (1.5, 0.0), (-1.5, 0.0), (0.0, 1.5), (0.0, -1.5)]
            .iter()
            .any(|&(dx, dy)| plan.ink_at(p + Point::new(dx, dy)))
    };
    let steps = (radius * std::f64::consts::FRAC_PI_2 / 2.0).ceil().clamp(12.0, 600.0) as usize;
    let mut best = (0.0, radius);
    let mut r = 0.93 * radius;
    while r <= 1.07 * radius {
        let hits = (0..steps)
            .filter(|&k| {
                // The ends touch jambs and leaf, so only the middle counts.
                let a = (0.12 + 0.76 * (k as f64 + 0.5) / steps as f64) * std::f64::consts::FRAC_PI_2;
                near(hinge + closed * (r * a.cos()) + side * (r * a.sin()))
            })
            .count();
        let support = hits as f64 / steps as f64;
        if support > best.0 {
            best = (support, r);
        }
        r += 1.0;
    }
    best
}

/// A swing drawn in pieces (crossed by other linework) does not yield a fitted
/// arc; test directly for a quarter circle with its leaf.
fn trace_door(plan: &mut PlanEvidence, a: Point, b: Point) -> Option<DoorMatch> {
    let width = a.distance(b);
    if width < 16.0 {
        return None;
    }
    let dir = (b - a).normalized();
    let leaf_drawn = |plan: &PlanEvidence, hinge: Point, side: Point, r: f64| {
        let offsets = [-1.5, 0.0, 1.5];
        offsets
            .iter()
            .map(|&d| {
                let shift = dir * d;
                plan.ink_fraction(Segment::new(hinge + side * (0.2 * r) + shift, hinge + side * (0.95 * r) + shift))
            })
            .fold(0.0, f64::max)
            > 0.8
    };
    // Two half-width leaves swinging to the same side.
    for side in [dir.perp(), -dir.perp()] {
        let half = width / 2.0;
        let (first, r1) = swing_support(plan, a, dir, side, half);
        let (second, r2) = swing_support(plan, b, -dir, side, half);
        if first >= 0.8 && second >= 0.8 && leaf_drawn(plan, a, side, r1) && leaf_drawn(plan, b, side, r2) {
            explain_swing(plan, a, side, r1);
            explain_swing(plan, b, side, r2);
            let swing = if dir.cross(side) > 0.0 { 1 } else { -1 };
            return Some(DoorMatch {
                kind: OpeningKind::Door { hinge: Hinge::A, swing, leaves: 2, open_angle_deg: 90.0 },
                confidence: 0.4 * (first + second),
                arcs: Vec::new(),
            });
        }
    }
    let mut best: Option<(f64, f64, Hinge, Point, f64)> = None;
    for (hinge, at, closed) in [(Hinge::A, a, dir), (Hinge::B, b, -dir)] {
        for side in [dir.perp(), -dir.perp()] {
            let (support, r) = swing_support(plan, at, closed, side, width);
            if support >= 0.8 && leaf_drawn(plan, at, side, r) && best.is_none_or(|x| support > x.0) {
                best = Some((support, r, hinge, side, if dir.cross(side) > 0.0 { 1.0 } else { -1.0 }));
            }
        }
    }
    let (support, r, hinge, side, swing) = best?;
    explain_swing(plan, if matches!(hinge, Hinge::A) { a } else { b }, side, r);
    Some(DoorMatch {
        kind: OpeningKind::Door { hinge, swing: swing as i8, leaves: 1, open_angle_deg: 90.0 },
        confidence: 0.8 * support,
        arcs: Vec::new(),
    })
}

/// Mark the fragments of a traced swing as explained.
fn explain_swing(plan: &mut PlanEvidence, at: Point, side: Point, r: f64) {
    let on_swing = |p: Point| (p.distance(at) - r).abs() <= 3.5 && (p - at).dot(side) >= -3.0;
    for (i, l) in plan.lines.iter().enumerate() {
        let s = l.segment;
        if [s.a, s.midpoint(), s.b].into_iter().all(on_swing) {
            plan.line_used[i] = true;
        }
    }
    for (i, arc) in plan.arcs.iter().enumerate() {
        if (0..=4).all(|k| on_swing(arc.point_at(f64::from(k) / 4.0))) {
            plan.arc_used[i] = true;
        }
    }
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

fn classify(plan: &mut PlanEvidence, host: (usize, bool), a: Point, b: Point, t: f64) -> (Opening, bool) {
    let (wall, outline) = host;
    if let Some(m) = find_door(plan, a, b, t).or_else(|| trace_door(plan, a, b)) {
        for i in m.arcs {
            plan.arc_used[i] = true;
        }
        consume_door_leaves(plan, a, b, t);
        consume_span_lines(plan, a, b, t);
        return (Opening { wall, a, b, kind: m.kind, confidence: m.confidence }, true);
    }
    let lines = glazing_lines(plan, a, b, t);
    // Outline walls already contribute two face lines.
    let needed = if outline { 3 } else { 2 };
    if lines >= needed {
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

/// Move each end of a gap past any wall fill it starts in.
fn trim_solid(plan: &PlanEvidence, a: Point, b: Point, t: f64) -> (Point, Point) {
    let trimmed = |from: Point, to: Point| {
        let step = (to - from).normalized();
        let limit = 0.3 * from.distance(to);
        let mut d = 0.0;
        while d < limit && plan.solid_at(from + step * (d + 0.5)) {
            d += 1.0;
        }
        from + step * d
    };
    let (p, q) = (trimmed(a, b), trimmed(b, a));
    if p.distance(q) >= MIN_WIDTH * t { (p, q) } else { (a, b) }
}

/// Whether neither face of a double-line wall is drawn at `p`.
fn open_at(plan: &PlanEvidence, p: Point, normal: Point, t: f64) -> bool {
    ![-0.5, 0.5].iter().any(|side| (-2..=2).any(|d| plan.ink_at(p + normal * (side * t + f64::from(d)))))
}

/// Fraction of the span along which a double-line wall has no face.
fn open_share(plan: &PlanEvidence, a: Point, b: Point, t: f64) -> f64 {
    let dir = (b - a).normalized();
    let steps = a.distance(b).round().max(1.0) as usize;
    let open = (0..steps).filter(|&k| open_at(plan, a + dir * (k as f64 + 0.5), dir.perp(), t)).count();
    open as f64 / steps as f64
}

/// Move each end of a gap in a double-line wall up to the jamb: the line across
/// the wall where its faces stop.
fn trim_to_jambs(plan: &PlanEvidence, a: Point, b: Point, t: f64) -> (Point, Point) {
    let width = a.distance(b);
    let trimmed = |from: Point, to: Point| {
        let step = (to - from).normalized();
        let normal = step.perp();
        let mut d = 0.0;
        while d < width && !open_at(plan, from + step * (d + 0.5), normal, t) {
            d += 1.0;
        }
        if d < 3.0 || d >= width {
            return from;
        }
        // The jamb is at, or just before, the last position with a face.
        let cap = |x: f64| {
            let at = from + step * x;
            plan.ink_fraction(Segment::new(at - normal * (0.4 * t), at + normal * (0.4 * t))) > 0.8
        };
        (0..5).map(|back| d - f64::from(back)).find(|&x| cap(x)).map_or(from, |x| from + step * x)
    };
    let (p, q) = (trimmed(a, b), trimmed(b, a));
    if (q - p).dot(b - a) > 0.0 && p.distance(q) >= MIN_WIDTH * t { (p, q) } else { (a, b) }
}

/// Whether a gap is only the place where other walls meet this one: their
/// ends cover it, so nothing is open there.
fn junction_fills(slots: &[Option<WallDraft>], host: (usize, usize), gap: Segment) -> bool {
    let dir = gap.direction();
    let mut covered: Vec<(f64, f64)> = slots
        .iter()
        .enumerate()
        .filter(|&(k, _)| k != host.0 && k != host.1)
        .filter_map(|(_, w)| w.as_ref())
        .flat_map(|w| {
            let WallAxis::Line(c) = w.axis else { return Vec::new() };
            if c.direction().dot(dir).abs() > 0.9 {
                return Vec::new();
            }
            let half = w.thickness / 2.0 + 2.0;
            [c.a, c.b]
                .into_iter()
                .filter(|&end| gap.line_distance(end) <= w.thickness)
                .map(|end| (gap.project(end) * gap.length() - half, gap.project(end) * gap.length() + half))
                .collect()
        })
        .collect();
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut reached = 0.0;
    for (from, to) in covered {
        if from > reached + 3.0 {
            break;
        }
        reached = f64::max(reached, to);
    }
    reached >= gap.length() - 3.0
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
        // A third piece of the same wall inside the gap means these two ends do
        // not face each other.
        let occupied = slots.iter().enumerate().any(|(k, w)| {
            k != i
                && k != j
                && w.is_some_and(|w| {
                    let WallAxis::Line(c) = w.axis else { return false };
                    let (lo, hi) = Segment::new(pa, pb).projected_interval(&c);
                    c.angle_between(&merged) < 0.05
                        && merged.line_distance(c.midpoint()) <= t / 2.0
                        && hi.min(pa.distance(pb)) - lo.max(0.0) > 1.0
                })
        });
        if occupied {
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
        let outline = plan.solid_fraction(s) < 0.3;
        // A gap between wall pieces can reach past the jamb: up to the next
        // junction in a double-line drawing, or into a piece cut short.
        let (pa, pb) = if outline { trim_to_jambs(plan, pa, pb, t) } else { trim_solid(plan, pa, pb, t) };
        let opening = if junction_fills(&slots, (i, j), Segment::new(pa, pb)) {
            None
        } else {
            let (opening, evidenced) = classify(plan, (i, outline), pa, pb, t);
            // Without door or window evidence only moderate widths are credible.
            if !evidenced && pa.distance(pb) > 14.0 * t {
                continue;
            }
            // A face line running along the whole gap means the wall goes on.
            (evidenced || !outline || open_share(plan, pa, pb, t) > 0.4).then_some(opening)
        };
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
        openings.extend(opening);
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

/// Windows in outline drawings: the faces run through and a third line lies
/// along the middle of the wall.
pub(crate) fn glazed_spans(plan: &mut PlanEvidence, walls: &[WallDraft]) -> Vec<Opening> {
    let mut openings = Vec::new();
    for (i, w) in walls.iter().enumerate() {
        let WallAxis::Line(s) = w.axis else { continue };
        // Only walls that are not filled can show their glazing this way.
        if plan.solid_fraction(s) > 0.3 {
            continue;
        }
        let t = w.thickness;
        for k in 0..plan.lines.len() {
            let l = plan.lines[k].segment;
            if plan.line_used[k]
                || l.length() < (2.0 * t).max(20.0)
                || l.angle_between(&s) > 0.04
                || s.line_distance(l.midpoint()) > 0.22 * t
                || s.line_distance(l.a) > 0.22 * t + 1.0
            {
                continue;
            }
            let (lo, hi) = s.projected_interval(&l);
            let (lo, hi) = (lo.max(0.0), hi.min(s.length()));
            if hi - lo < 0.9 * l.length() || hi - lo > MAX_WIDTH * t {
                continue;
            }
            let dir = s.direction();
            let (a, b) = (s.a + dir * lo, s.a + dir * hi);
            consume_span_lines(plan, a, b, t);
            openings.push(Opening { wall: i, a, b, kind: OpeningKind::Window, confidence: 0.75 });
        }
    }
    openings
}

/// Distance along the ray from `p` to the face of the first crossing wall.
/// Walls are lengthened by their thickness so that a ray also finds a corner
/// that has not been closed yet.
pub(crate) fn cast_to_wall(walls: &[WallDraft], skip: usize, p: Point, dir: Point, max: f64) -> Option<(f64, usize)> {
    let own = walls[skip].thickness;
    let ray = Segment::new(p, p + dir * max);
    let mut best: Option<(f64, usize)> = None;
    for (j, w) in walls.iter().enumerate() {
        if j == skip {
            continue;
        }
        let axis = match w.axis {
            WallAxis::Line(s) => {
                let reach = s.direction() * w.thickness.max(own);
                WallAxis::Line(Segment::new(s.a - reach, s.b + reach))
            }
            arc => arc,
        };
        let outline = axis.footprint(w.thickness).outer;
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
            // A stub of the crossing corner is not part of the opening.
            let (a, b) = trim_solid(plan, a, b, t);
            if plan.solid_fraction(Segment::new(a.lerp(b, 0.05), a.lerp(b, 0.95))) > 0.4 {
                continue;
            }
            let outline = plan.solid_fraction(s) < 0.3;
            let (opening, evidenced) = classify(plan, (i, outline), a, b, t);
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
