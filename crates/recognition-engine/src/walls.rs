use document_model::WallAxis;
use geometry_engine::{Arc, BBox, Point, Segment, Tolerances, normalize_angle, ring_area};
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

/// A thin line closed at both ends by oblique ticks or arrow strokes is a
/// dimension line and never a wall face.
fn is_dimension_line(plan: &PlanEvidence, index: usize) -> bool {
    let s = plan.lines[index].segment;
    let tolerance = (2.0 * plan.stroke_thin).max(4.0);
    let ticked = |end: Point| {
        plan.lines.iter().enumerate().any(|(j, m)| {
            let m = m.segment;
            j != index
                && m.length() <= (0.2 * s.length()).min(30.0 * plan.stroke_thin.max(2.0))
                && m.distance_to(end) <= tolerance
                && (25f64.to_radians()..=65f64.to_radians()).contains(&s.angle_between(&m))
        })
    };
    s.length() >= 12.0 * plan.stroke_thin.max(2.0) && ticked(s.a) && ticked(s.b)
}

struct LinePair {
    /// Face-to-face thickness.
    d: f64,
    /// The longer line; its direction defines the axis.
    i: usize,
    j: usize,
    /// Overlapping stretch, measured along line `i`.
    lo: f64,
    hi: f64,
}

/// A pair drawn inside the band of a slightly thicker pair is glazing or a
/// threshold, not a thinner wall.
fn nested_in(plan: &PlanEvidence, inner: &LinePair, outer: &LinePair) -> bool {
    if outer.d < 1.5 * inner.d || outer.d > 2.8 * inner.d {
        return false;
    }
    let base = plan.lines[inner.i].segment;
    let dir = base.direction();
    let n = dir.perp();
    let offset = |k: usize| (plan.lines[k].segment.midpoint() - base.a).dot(n);
    if base.angle_between(&plan.lines[outer.i].segment) > PARALLEL / 2.0 {
        return false;
    }
    let (o1, o2) = (offset(outer.i), offset(outer.j));
    let (low, high) = (o1.min(o2) - 1.5, o1.max(o2) + 1.5);
    if ![inner.i, inner.j].iter().all(|&k| offset(k) >= low && offset(k) <= high) {
        return false;
    }
    let along = |k: usize, u: f64| {
        let l = plan.lines[k].segment;
        (l.a + l.direction() * u - base.a).dot(dir)
    };
    let (a, b) = (along(outer.i, outer.lo), along(outer.i, outer.hi));
    let overlap = inner.hi.min(a.max(b)) - inner.lo.max(a.min(b));
    overlap >= 0.6 * (inner.hi - inner.lo)
}

/// Walls drawn as two thin parallel lines (empty or hatched in between).
pub(crate) fn from_double_lines(plan: &PlanEvidence, range: (f64, f64), solid: &[WallDraft]) -> Vec<WallDraft> {
    let solid_length: f64 = solid.iter().map(|w| w.axis.length()).sum();
    let outline_style = solid_length < 0.6 * plan.width.max(plan.height);
    let t_solid = typical_thickness(solid);
    let min_t = range.0.max(2.0 * plan.stroke_thin + 2.0);
    let min_len = (2.5 * min_t).max(24.0);
    let dimension: Vec<bool> = (0..plan.lines.len()).map(|i| is_dimension_line(plan, i)).collect();

    let mut pairs: Vec<LinePair> = Vec::new();
    for i in 0..plan.lines.len() {
        let a = plan.lines[i].segment;
        if a.length() < min_len || dimension[i] || plan.line_used[i] {
            continue;
        }
        for j in i + 1..plan.lines.len() {
            let b = plan.lines[j].segment;
            if b.length() < min_len || dimension[j] || plan.line_used[j] || a.angle_between(&b) > PARALLEL / 2.0 {
                continue;
            }
            let d = a.line_distance(b.midpoint()) + plan.stroke_thin;
            if d >= min_t && d <= range.1.min(90.0) && a.overlap_length(&b) >= (2.5 * d).max(min_len) {
                let (i, j) = if a.length() >= b.length() { (i, j) } else { (j, i) };
                let longer = plan.lines[i].segment;
                let (lo, hi) = longer.projected_interval(&plan.lines[j].segment);
                pairs.push(LinePair { d, i, j, lo: lo.max(0.0), hi: hi.min(longer.length()) });
            }
        }
    }
    let nested: Vec<bool> = pairs.iter().map(|p| pairs.iter().any(|o| nested_in(plan, p, o))).collect();
    let mut keep = nested.iter().map(|n| !n);
    pairs.retain(|_| keep.next().unwrap_or(true));

    pairs.sort_by(|a, b| a.d.total_cmp(&b.d).then((a.i, a.j).cmp(&(b.i, b.j))));
    let mut covered = vec![Coverage::default(); plan.lines.len()];
    let mut walls: Vec<WallDraft> = Vec::new();
    for LinePair { d, i, j, lo, hi } in pairs {
        let a = plan.lines[i].segment;
        let b = plan.lines[j].segment;
        let dir = a.direction();
        let side = dir.perp() * dir.perp().dot(b.midpoint() - a.a).signum();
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
            // A single line along the middle is window glazing.
            let interior = plan.ink_fraction(axis);
            if interior > 0.9 || (!outline_style && (interior > 0.45 || t_solid.is_some_and(|ts| t < 0.45 * ts))) {
                continue;
            }
            covered[i].add(u0, u1);
            covered[j].add(base.min(end), base.max(end));
            let confidence = 0.75 * (1.0 - interior.min(0.5));
            walls.push(WallDraft { axis: WallAxis::Line(axis), thickness: t, confidence });
        }
    }
    drop_thickness_outliers(&mut walls);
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

/// A few pairs far thicker than the rest are lines that merely run parallel
/// (for example a dimension line beside a facade).
fn drop_thickness_outliers(walls: &mut Vec<WallDraft>) {
    let Some(typical) = typical_thickness(walls) else { return };
    let total: f64 = walls.iter().map(|w| w.axis.length()).sum();
    let heavy: f64 = walls.iter().filter(|w| w.thickness > 2.8 * typical).map(|w| w.axis.length()).sum();
    if heavy < 0.25 * total {
        walls.retain(|w| w.thickness <= 2.8 * typical);
    }
}

/// Curved walls drawn as two concentric thin arcs.
pub(crate) fn from_double_arcs(plan: &mut PlanEvidence, range: (f64, f64)) -> Vec<WallDraft> {
    let mut order: Vec<usize> = (0..plan.arcs.len()).collect();
    order.sort_by(|&a, &b| plan.arcs[b].length().total_cmp(&plan.arcs[a].length()));
    let mut walls = Vec::new();
    for &i in &order {
        if plan.arc_used[i] {
            continue;
        }
        let one = plan.arcs[i];
        let partner = order.iter().copied().find(|&j| {
            let other = plan.arcs[j];
            let d = (other.radius - one.radius).abs() + plan.stroke_thin;
            j != i
                && !plan.arc_used[j]
                && d >= range.0
                && d <= range.1.min(90.0)
                && one.radius.min(other.radius) >= 3.0 * d
                && other.center.distance(one.center) <= 0.35 * d + 0.02 * one.radius
                && angular_overlap(&one, &other).is_some_and(|(_, sweep)| sweep >= 0.7 * one.sweep.min(other.sweep))
        });
        let Some(j) = partner else { continue };
        let other = plan.arcs[j];
        let Some((start, sweep)) = angular_overlap(&one, &other) else { continue };
        let t = (other.radius - one.radius).abs() + plan.stroke_thin;
        let axis = Arc::new(one.center.midpoint(other.center), (one.radius + other.radius) / 2.0, start, sweep);
        let on = axis.tessellate(1.0);
        let interior = on.iter().filter(|&&p| plan.ink_at(p)).count() as f64 / on.len() as f64;
        if axis.length() < 3.0 * t || interior > 0.45 {
            continue;
        }
        plan.arc_used[i] = true;
        plan.arc_used[j] = true;
        walls.push(WallDraft { axis: WallAxis::Arc(axis), thickness: t, confidence: 0.75 * (1.0 - interior) });
    }
    walls
}

/// Short pieces of wall between an opening and a junction are too small to be
/// found from their faces. Recover them from filled blocks and door arcs.
pub(crate) fn recover_stubs(plan: &mut PlanEvidence, walls: &mut Vec<WallDraft>, tol: &Tolerances) {
    let mut stubs = block_stubs(plan, walls);
    stubs.extend(jamb_stubs(plan, walls, tol));
    walls.extend(stubs);
    walls.extend(corner_stubs(plan, typical_thickness(walls)));
}

/// An L-shaped filled block is the corner left between two openings. Each of
/// its arms is a wall stub; the block itself is consumed.
fn corner_stubs(plan: &mut PlanEvidence, typical: Option<f64>) -> Vec<WallDraft> {
    let Some(t) = typical else { return Vec::new() };
    let mut out = Vec::new();
    plan.blobs.retain(|blob| {
        let b = BBox::from_points(blob.outline.iter().copied());
        let (w, h) = (b.width(), b.height());
        let area = ring_area(&blob.outline).abs();
        // Room for both arms, stubby, and clearly not a filled rectangle.
        if w.min(h) < 1.25 * t || w.max(h) > 8.0 * t || area > 0.84 * w * h {
            return true;
        }
        for (x, sx) in [(b.min.x, 1.0), (b.max.x, -1.0)] {
            for (y, sy) in [(b.min.y, 1.0), (b.max.y, -1.0)] {
                // Arm thickness from the area of an L with these overall sides:
                // area = s·(w + h − s).
                let d = (w + h) * (w + h) - 4.0 * area;
                let s = (w + h - d.max(0.0).sqrt()) / 2.0;
                if !(0.7 * t..=1.35 * t).contains(&s) {
                    continue;
                }
                // Sample the edges too: a few vertices alone can also
                // describe a round column.
                let ring = &blob.outline;
                let on_arms = (0..ring.len()).all(|i| {
                    let edge = Segment::new(ring[i], ring[(i + 1) % ring.len()]);
                    (0..8).all(|k| {
                        let p = edge.point_at(f64::from(k) / 8.0);
                        let (u, v) = ((p.x - x) * sx, (p.y - y) * sy);
                        u <= s + 0.2 * t || v <= s + 0.2 * t
                    })
                });
                if on_arms {
                    let corner = Point::new(x + sx * s / 2.0, y + sy * s / 2.0);
                    for end in [Point::new(x + sx * w, corner.y), Point::new(corner.x, y + sy * h)] {
                        let axis = WallAxis::Line(Segment::new(corner, end));
                        out.push(WallDraft { axis, thickness: s, confidence: 0.75 });
                    }
                    return false;
                }
            }
        }
        true
    });
    out
}

/// Filled blocks in line with a wall, of its thickness, with opening linework
/// attached to them.
fn block_stubs(plan: &PlanEvidence, walls: &[WallDraft]) -> Vec<WallDraft> {
    let mut out = Vec::new();
    for blob in &plan.blobs {
        let area = ring_area(&blob.outline).abs();
        let found = walls.iter().find_map(|w| {
            {
                let WallAxis::Line(s) = w.axis else { return None };
                let (t, dir) = (w.thickness, s.direction());
                let n = dir.perp();
                let span = |f: Point| {
                    blob.outline
                        .iter()
                        .map(|&p| (p - s.a).dot(f))
                        .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
                };
                let ((u0, u1), (v0, v1)) = (span(dir), span(n));
                let fits = ((v0 + v1) / 2.0).abs() <= 0.2 * t
                    && (0.75..=1.25).contains(&((v1 - v0) / t))
                    && u1 - u0 <= 3.0 * t
                    && area >= 0.85 * (u1 - u0) * (v1 - v0)
                    && u0.max(u1 - s.length()) <= 24.0 * t
                    && -u1 <= 24.0 * t;
                if !fits {
                    return None;
                }
                // Columns stand free; a jamb has glazing, leaf or arc lines beside it.
                let attached = [u0 - 4.0, u1 + 4.0].iter().any(|&u| {
                    (0..=8).any(|k| {
                        let v = (k as f64 / 8.0 - 0.5) * (t + 4.0);
                        plan.ink_at(s.a + dir * u + n * v)
                    })
                });
                attached.then(|| Segment::new(s.a + dir * u0, s.a + dir * u1))
            }
            .map(|axis| (axis, w.thickness))
        });
        if let Some((axis, thickness)) = found {
            out.push(WallDraft { axis: WallAxis::Line(axis), thickness, confidence: 0.8 });
        }
    }
    out
}

/// A swing arc whose far jamb has no wall, but which is a short, drawn distance
/// from a crossing wall, implies a stub between them.
fn jamb_stubs(plan: &PlanEvidence, walls: &[WallDraft], tol: &Tolerances) -> Vec<WallDraft> {
    let mut out: Vec<WallDraft> = Vec::new();
    for (i, arc) in plan.arcs.iter().enumerate() {
        if plan.arc_used[i] || arc.sweep < 0.7 || arc.sweep > 3.4 {
            continue;
        }
        for (k, host) in walls.iter().enumerate() {
            let WallAxis::Line(s) = host.axis else { continue };
            let (t, dir) = (host.thickness, s.direction());
            if arc.radius < 2.0 * t || arc.radius > 24.0 * t || s.line_distance(arc.center) > t / 2.0 + tol.snap {
                continue;
            }
            for end in [arc.start_point(), arc.end_point()] {
                let radial = (end - arc.center).normalized();
                if radial.cross(dir).abs() > 0.1 {
                    continue;
                }
                let near = s.a + dir * (arc.center - s.a).dot(dir);
                let far = near + dir * (radial.dot(dir).signum() * arc.radius);
                for (jamb, other) in [(near, far), (far, near)] {
                    let has_wall = walls.iter().chain(&out).any(|w| w.axis.distance_to(jamb) <= tol.snap + 0.3 * t);
                    // The other jamb must be where the host wall ends.
                    let anchored = s.a.distance(other).min(s.b.distance(other)) <= t.max(6.0) + tol.snap;
                    if has_wall || !anchored {
                        continue;
                    }
                    let outward = (jamb - other).normalized();
                    let reach = (4.0 * t).max(40.0);
                    let Some((distance, hit)) = crate::openings::cast_to_wall(walls, k, jamb, outward, reach) else {
                        continue;
                    };
                    let stop = jamb + outward * distance;
                    let drawn = |offset: f64| {
                        let n = dir.perp() * offset;
                        distance < 3.0 || plan.ink_fraction(Segment::new(jamb + n, stop + n)) > 0.6
                    };
                    let half = (t - plan.stroke_thin) / 2.0;
                    let solid = distance >= 3.0 && plan.solid_fraction(Segment::new(jamb, stop)) > 0.8;
                    if solid || (drawn(half) && drawn(-half)) {
                        let axis = Segment::new(jamb, stop + outward * (walls[hit].thickness / 2.0));
                        out.push(WallDraft { axis: WallAxis::Line(axis), thickness: t, confidence: 0.6 });
                    }
                }
            }
        }
    }
    out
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
    let walls_snapshot = walls.clone();
    let bridge = |a: &WallDraft, b: &WallDraft, gap: f64| {
        let (WallAxis::Line(s), WallAxis::Line(o)) = (a.axis, b.axis) else { return false };
        if gap <= tol.snap {
            return true;
        }
        let ends = [(s.a, o.a), (s.a, o.b), (s.b, o.a), (s.b, o.b)];
        let (p, q) =
            ends.into_iter().min_by(|x, y| x.0.distance(x.1).total_cmp(&y.0.distance(y.1))).unwrap_or((s.b, o.a));
        let t = a.thickness.max(b.thickness);
        // A facade is broken where a partition joins it; the partition ends
        // in the gap.
        let junction = gap <= 1.5 * t && {
            let middle = p.midpoint(q);
            walls_snapshot.iter().any(|w| {
                let WallAxis::Line(c) = w.axis else { return false };
                c.angle_between(&s) > 0.3 && c.distance_to(middle) <= t / 2.0 + w.thickness / 2.0 + tol.snap
            })
        };
        junction || (gap <= 4.0 * t && plan.solid_fraction(Segment::new(p, q)) > 0.92)
    };
    merge_collinear_walls(walls, tol, &bridge);
}

/// Square walls that are within 1° of the dominant direction (or its
/// perpendicular), when the drawing itself supports it.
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
            // Only when it moves the ends by no more than tracing noise: a
            // long wall one degree off is drawn that way.
            let shift = s.length() / 2.0 * d.abs();
            if d.abs() <= 1.0f64.to_radians() && shift <= (0.25 * w.thickness).max(1.5) {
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
