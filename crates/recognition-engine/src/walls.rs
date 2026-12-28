use document_model::WallAxis;
use geometry_engine::{Arc, Point, Segment, Tolerances, normalize_angle};
use topology_engine::{WallDraft, merge_collinear_walls};

use crate::{PlanEvidence, RecognitionOptions};

const PARALLEL: f64 = 4.0 * std::f64::consts::PI / 180.0;

/// Plausible wall thickness range in plan units.
pub(crate) fn thickness_range(plan: &PlanEvidence, options: &RecognitionOptions) -> (f64, f64) {
    let lo = options.min_wall_thickness.unwrap_or(plan.solid_min.max(5.0));
    let hi = options.max_wall_thickness.unwrap_or_else(|| (plan.width.max(plan.height) / 18.0).clamp(40.0, 220.0));
    (lo * 0.85, hi.max(lo + 1.0))
}

/// Sorted, disjoint intervals along a face that are already part of a wall.
#[derive(Default, Clone)]
struct Coverage(Vec<(f64, f64)>);

impl Coverage {
    fn uncovered(&self, lo: f64, hi: f64) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        let mut at = lo;
        for &(a, b) in &self.0 {
            if b <= at || a >= hi {
                continue;
            }
            if a > at {
                out.push((at, a.min(hi)));
            }
            at = at.max(b);
        }
        if at < hi {
            out.push((at, hi));
        }
        out
    }

    fn add(&mut self, lo: f64, hi: f64) {
        self.0.push((lo, hi));
        self.0.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
}

/// Pair opposite faces of solid strokes into wall axes.
pub(crate) fn from_solid_faces(plan: &PlanEvidence, range: (f64, f64)) -> Vec<WallDraft> {
    let faces = &plan.faces;
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for i in 0..faces.len() {
        let a = faces[i].segment;
        if a.length() < range.0 * 0.6 {
            continue;
        }
        let inward = faces[i].inward();
        for j in i + 1..faces.len() {
            let b = faces[j].segment;
            if inward.dot(faces[j].inward()) > -PARALLEL.cos() || a.angle_between(&b) > PARALLEL {
                continue;
            }
            let d = (b.midpoint() - a.a).dot(inward);
            if d >= range.0 && d <= range.1 && a.overlap_length(&b) >= (0.8 * d).max(4.0) {
                pairs.push((d, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));

    let mut covered = vec![Coverage::default(); faces.len()];
    let mut walls = Vec::new();
    for (_, i, j) in pairs {
        // Work along the longer face so its direction defines the axis.
        let (i, j) = if faces[i].segment.length() >= faces[j].segment.length() { (i, j) } else { (j, i) };
        let a = faces[i].segment;
        let b = faces[j].segment;
        let dir = a.direction();
        let inward = faces[i].inward();
        let (lo, hi) = a.projected_interval(&b);
        let (lo, hi) = (lo.max(0.0), hi.min(a.length()));
        for (u0, u1) in covered[i].uncovered(lo, hi) {
            // Thickness at this interval, allowing slightly converging faces.
            let mid = a.a + dir * ((u0 + u1) / 2.0);
            let Some(x) = Segment::new(mid, mid + inward).line_intersection(&b) else { continue };
            let t = x.t;
            if t < range.0 || t > range.1 || u1 - u0 < (0.8 * t).max(4.0) {
                continue;
            }
            // The same stretch must also be free on the other face.
            let base = b.project(a.a + dir * u0) * b.length();
            let end = b.project(a.a + dir * u1) * b.length();
            let free: f64 = covered[j].uncovered(base.min(end), base.max(end)).iter().map(|(x, y)| y - x).sum();
            if free < 0.5 * (u1 - u0) {
                continue;
            }
            let axis = Segment::new(a.a + dir * u0 + inward * (t / 2.0), a.a + dir * u1 + inward * (t / 2.0));
            let support = plan.solid_fraction(axis);
            if support < 0.8 {
                continue;
            }
            covered[i].add(u0, u1);
            covered[j].add(base.min(end), base.max(end));
            walls.push(WallDraft { axis: WallAxis::Line(axis), thickness: t, confidence: support });
        }
    }
    walls
}

/// Pair concentric curved faces into arc walls.
pub(crate) fn from_arc_faces(plan: &PlanEvidence, range: (f64, f64)) -> Vec<WallDraft> {
    let mut used = vec![false; plan.arc_faces.len()];
    let mut walls: Vec<WallDraft> = Vec::new();
    let mut order: Vec<usize> = (0..plan.arc_faces.len()).collect();
    order.sort_by(|&a, &b| plan.arc_faces[b].arc.length().total_cmp(&plan.arc_faces[a].arc.length()));
    for &i in &order {
        if used[i] || !plan.arc_faces[i].solid_outward {
            continue;
        }
        let inner = plan.arc_faces[i].arc;
        let partner = order.iter().copied().find(|&j| {
            let o = &plan.arc_faces[j];
            let d = o.arc.radius - inner.radius;
            !used[j]
                && !o.solid_outward
                && d >= range.0
                && d <= range.1
                && o.arc.center.distance(inner.center) <= 0.35 * d + 0.02 * inner.radius
                && angular_overlap(&inner, &o.arc).is_some()
        });
        let Some(j) = partner else { continue };
        let outer = plan.arc_faces[j].arc;
        let Some((start, sweep)) = angular_overlap(&inner, &outer) else { continue };
        let t = outer.radius - inner.radius;
        let center = inner.center.midpoint(outer.center);
        let axis = Arc::new(center, (inner.radius + outer.radius) / 2.0, start, sweep);
        if axis.length() < t {
            continue;
        }
        let on = axis.tessellate(1.0);
        let support = on.iter().filter(|&&p| plan.solid_at(p)).count() as f64 / on.len() as f64;
        if support < 0.75 {
            continue;
        }
        used[i] = true;
        used[j] = true;
        walls.push(WallDraft { axis: WallAxis::Arc(axis), thickness: t, confidence: support });
    }
    walls
}

/// Common angular range of two arcs as `(start, sweep)`.
fn angular_overlap(a: &Arc, b: &Arc) -> Option<(f64, f64)> {
    let (first, second) = if normalize_angle(b.start - a.start) <= a.sweep { (a, b) } else { (b, a) };
    let offset = normalize_angle(second.start - first.start);
    if offset > first.sweep {
        return None;
    }
    let sweep = (first.sweep - offset).min(second.sweep);
    (sweep > 0.2).then_some((second.start, sweep))
}

/// Walls drawn as two thin parallel lines (empty or hatched in between).
pub(crate) fn from_double_lines(plan: &PlanEvidence, range: (f64, f64), solid: &[WallDraft]) -> Vec<WallDraft> {
    let solid_length: f64 = solid.iter().map(|w| w.axis.length()).sum();
    let outline_style = solid_length < 0.6 * plan.width.max(plan.height);
    let t_solid = typical_thickness(solid);
    let min_t = range.0.max(3.0 * plan.stroke_thin + 2.0);
    let min_len = (2.5 * min_t).max(24.0);

    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for i in 0..plan.lines.len() {
        let a = plan.lines[i].segment;
        if a.length() < min_len {
            continue;
        }
        for j in i + 1..plan.lines.len() {
            let b = plan.lines[j].segment;
            if b.length() < min_len || a.angle_between(&b) > PARALLEL / 2.0 {
                continue;
            }
            let d = a.line_distance(b.midpoint()) + plan.stroke_thin;
            if d >= min_t && d <= range.1.min(90.0) && a.overlap_length(&b) >= (2.5 * d).max(min_len) {
                pairs.push((d, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut covered = vec![Coverage::default(); plan.lines.len()];
    let mut walls: Vec<WallDraft> = Vec::new();
    for (d, i, j) in pairs {
        let (i, j) = if plan.lines[i].segment.length() >= plan.lines[j].segment.length() { (i, j) } else { (j, i) };
        let a = plan.lines[i].segment;
        let b = plan.lines[j].segment;
        let dir = a.direction();
        let side = dir.perp() * dir.perp().dot(b.midpoint() - a.a).signum();
        let (lo, hi) = a.projected_interval(&b);
        let (lo, hi) = (lo.max(0.0), hi.min(a.length()));
        for (u0, u1) in covered[i].uncovered(lo, hi) {
            if u1 - u0 < 2.0 * d {
                continue;
            }
            let base = b.project(a.a + dir * u0) * b.length();
            let end = b.project(a.a + dir * u1) * b.length();
            let free: f64 = covered[j].uncovered(base.min(end), base.max(end)).iter().map(|(x, y)| y - x).sum();
            if free < 0.5 * (u1 - u0) {
                continue;
            }
            // Contour-to-contour: the drawn faces are the line centres.
            let gap = a.line_distance(b.midpoint());
            let t = gap + plan.stroke_thin;
            let axis = Segment::new(a.a + dir * u0 + side * (gap / 2.0), a.a + dir * u1 + side * (gap / 2.0));
            // Lines inside the band of a solid wall (window glazing, thresholds)
            // belong to that wall, not to a second one.
            let glazing = solid.iter().any(|w| {
                let WallAxis::Line(s) = w.axis else { return false };
                if s.angle_between(&axis) > PARALLEL || s.line_distance(axis.midpoint()) > w.thickness / 2.0 + 3.0 {
                    return false;
                }
                let (lo, hi) = s.projected_interval(&axis);
                lo - s.length() <= 24.0 * w.thickness && -hi <= 24.0 * w.thickness
            });
            if glazing {
                continue;
            }
            // The interior must be empty or hatched, not another solid wall.
            let interior = plan.ink_fraction(axis);
            if interior > 0.45 || (!outline_style && t_solid.is_some_and(|ts| t < 0.45 * ts)) {
                continue;
            }
            covered[i].add(u0, u1);
            covered[j].add(base.min(end), base.max(end));
            walls.push(WallDraft { axis: WallAxis::Line(axis), thickness: t, confidence: 0.75 * (1.0 - interior) });
        }
    }
    if !outline_style {
        // Among solid walls, only accept partitions that join them at both ends.
        walls.retain(|w| {
            [w.axis.start(), w.axis.end()]
                .iter()
                .all(|&p| solid.iter().any(|s| s.axis.distance_to(p) <= s.thickness * 1.2 + w.thickness))
        });
    }
    walls
}

/// Length-weighted median thickness.
pub(crate) fn typical_thickness(walls: &[WallDraft]) -> Option<f64> {
    let mut v: Vec<(f64, f64)> = walls.iter().map(|w| (w.thickness, w.axis.length())).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half: f64 = v.iter().map(|x| x.1).sum::<f64>() / 2.0;
    let mut acc = 0.0;
    v.iter()
        .find(|x| {
            acc += x.1;
            acc >= half
        })
        .map(|x| x.0)
}

/// Join fragments of one wall: overlapping, or bridged by solid material.
pub(crate) fn merge(plan: &PlanEvidence, walls: &mut Vec<WallDraft>, tol: &Tolerances) {
    let bridge = |a: &WallDraft, b: &WallDraft, gap: f64| {
        let (WallAxis::Line(s), WallAxis::Line(o)) = (a.axis, b.axis) else { return false };
        if gap <= tol.snap {
            return true;
        }
        let ends = [(s.a, o.a), (s.a, o.b), (s.b, o.a), (s.b, o.b)];
        let (p, q) =
            ends.into_iter().min_by(|x, y| x.0.distance(x.1).total_cmp(&y.0.distance(y.1))).unwrap_or((s.b, o.a));
        gap <= 4.0 * a.thickness.max(b.thickness) && plan.solid_fraction(Segment::new(p, q)) > 0.92
    };
    merge_collinear_walls(walls, tol, &bridge);
}

/// Square walls within 1° of the dominant direction (or its perpendicular).
pub(crate) fn orthogonalize(walls: &mut [WallDraft]) {
    let quarter = std::f64::consts::FRAC_PI_2;
    let mut bins = [0.0f64; 180];
    for w in walls.iter() {
        if let WallAxis::Line(s) = w.axis {
            let a = s.undirected_angle().rem_euclid(quarter);
            bins[((a / quarter * 180.0) as usize).min(179)] += s.length();
        }
    }
    let Some(peak) = (0..180).max_by(|&a, &b| {
        let smooth = |i: usize| (0..5).map(|k| bins[(i + 178 + k) % 180]).sum::<f64>();
        smooth(a).total_cmp(&smooth(b))
    }) else {
        return;
    };
    // Length-weighted mean of the angles near the peak.
    let center = (peak as f64 + 0.5) * quarter / 180.0;
    let wrap = |d: f64| (d + quarter / 2.0).rem_euclid(quarter) - quarter / 2.0;
    let (mut num, mut den) = (0.0, 0.0);
    for w in walls.iter() {
        if let WallAxis::Line(s) = w.axis {
            let d = wrap(s.undirected_angle() - center);
            if d.abs() < 1.5f64.to_radians() {
                num += d * s.length();
                den += s.length();
            }
        }
    }
    if den == 0.0 {
        return;
    }
    let mut dominant = center + num / den;
    // A drawing that was deskewed should come out exactly horizontal/vertical.
    if wrap(dominant).abs() < 0.3f64.to_radians() {
        dominant = 0.0;
    }
    for w in walls.iter_mut() {
        if let WallAxis::Line(s) = w.axis {
            let d = wrap(s.undirected_angle() - dominant);
            if d.abs() <= 1.0f64.to_radians() {
                let m = s.midpoint();
                w.axis = WallAxis::Line(Segment::new(s.a.rotate_about(m, -d), s.b.rotate_about(m, -d)));
            }
        }
    }
    // Align walls that lie on one line so later passes see them as collinear.
    align_offsets(walls, dominant);
}

fn align_offsets(walls: &mut [WallDraft], dominant: f64) {
    for turn in [0.0, std::f64::consts::FRAC_PI_2] {
        let dir = Point::from_angle(dominant + turn);
        let n = dir.perp();
        let mut group: Vec<(f64, usize)> = walls
            .iter()
            .enumerate()
            .filter_map(|(i, w)| match w.axis {
                WallAxis::Line(s) if s.direction().dot(dir).abs() > 0.99999 => Some((s.a.dot(n), i)),
                _ => None,
            })
            .collect();
        group.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut k = 0;
        while k < group.len() {
            let mut end = k + 1;
            let reach = 0.2 * walls[group[k].1].thickness;
            while end < group.len() && group[end].0 - group[k].0 <= reach {
                end += 1;
            }
            let total: f64 = group[k..end].iter().map(|&(_, i)| walls[i].axis.length()).sum();
            let mean: f64 = group[k..end].iter().map(|&(o, i)| o * walls[i].axis.length()).sum::<f64>() / total;
            for &(o, i) in &group[k..end] {
                if let WallAxis::Line(s) = walls[i].axis {
                    let shift = n * (mean - o);
                    walls[i].axis = WallAxis::Line(Segment::new(s.a + shift, s.b + shift));
                }
            }
            k = end;
        }
    }
}

/// Give walls of practically equal thickness exactly the same value.
pub(crate) fn unify_thickness(walls: &mut [WallDraft]) {
    let mut order: Vec<usize> = (0..walls.len()).collect();
    order.sort_by(|&a, &b| walls[a].thickness.total_cmp(&walls[b].thickness));
    let mut k = 0;
    while k < order.len() {
        let base = walls[order[k]].thickness;
        let mut end = k + 1;
        while end < order.len() && walls[order[end]].thickness - base <= (0.12 * base).max(1.5) {
            end += 1;
        }
        let total: f64 = order[k..end].iter().map(|&i| walls[i].axis.length()).sum();
        let mean: f64 =
            order[k..end].iter().map(|&i| walls[i].thickness * walls[i].axis.length()).sum::<f64>() / total.max(1e-9);
        let value = (mean * 2.0).round() / 2.0;
        for &i in &order[k..end] {
            walls[i].thickness = value;
        }
        k = end;
    }
}

/// Remove slivers that neither connect to anything nor host an opening.
pub(crate) fn drop_fragments(
    walls: &mut Vec<WallDraft>,
    openings: &mut [crate::openings::Opening],
    tol: &Tolerances,
) {
    let touches = |i: usize, p: Point, walls: &[WallDraft]| {
        walls.iter().enumerate().any(|(j, o)| i != j && o.axis.distance_to(p) <= tol.snap + o.thickness / 2.0)
    };
    let keep: Vec<bool> = (0..walls.len())
        .map(|i| {
            let w = &walls[i];
            openings.iter().any(|o| o.wall == i)
                || w.axis.length() >= 1.6 * w.thickness
                || (touches(i, w.axis.start(), walls) && touches(i, w.axis.end(), walls))
                || (w.axis.length() >= 0.8 * w.thickness
                    && (touches(i, w.axis.start(), walls) || touches(i, w.axis.end(), walls)))
        })
        .collect();
    let mut remap = Vec::with_capacity(walls.len());
    let mut next = 0;
    for &k in &keep {
        remap.push(next);
        next += usize::from(k);
    }
    let mut i = 0;
    walls.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    for o in openings {
        o.wall = remap[o.wall];
    }
}
