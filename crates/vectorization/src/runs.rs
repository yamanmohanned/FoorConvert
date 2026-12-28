//! Splits a dense pixel path into straight runs and circular arcs.

use geometry_engine::{Arc, Point, Segment, fit_circle, fit_line, simplify_rdp};

#[derive(Clone, Copy, Debug)]
pub enum Primitive {
    Line(Segment),
    Arc(Arc),
}

const EPSILON: f64 = 1.3;

/// `points` is an ordered path; `closed` marks a loop (last connects to first).
pub fn segment_path(points: &[Point], closed: bool) -> Vec<Primitive> {
    if points.len() < 2 {
        return Vec::new();
    }
    let mut pts = points.to_vec();
    if closed && pts.len() >= 8 {
        // Start the loop at a corner: the point farthest from the centroid.
        let c = pts.iter().fold(Point::ZERO, |a, &b| a + b) / pts.len() as f64;
        let start = (0..pts.len()).max_by(|&i, &j| pts[i].distance(c).total_cmp(&pts[j].distance(c))).unwrap_or(0);
        pts.rotate_left(start);
        pts.push(pts[0]);
    }
    let mut vertices = if closed && pts.len() >= 8 {
        // Split at the far side so RDP never sees a zero-length chord.
        let far = (0..pts.len())
            .max_by(|&i, &j| pts[i].distance(pts[0]).total_cmp(&pts[j].distance(pts[0])))
            .unwrap_or(pts.len() / 2);
        let mut a = simplify_rdp(&pts[..=far], EPSILON);
        let b = simplify_rdp(&pts[far..], EPSILON);
        a.extend(b.into_iter().skip(1).map(|i| i + far));
        a
    } else {
        simplify_rdp(&pts, EPSILON)
    };
    vertices.dedup();

    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < vertices.len() {
        if let Some((end, arc)) = arc_from(&pts, &vertices, i) {
            out.push(Primitive::Arc(arc));
            i = end;
            continue;
        }
        // Greedily extend a straight run while the samples stay on one line.
        let mut end = i + 1;
        while end + 1 < vertices.len() {
            let samples = inner(&pts, vertices[i], vertices[end + 1]);
            match fit_line(samples) {
                Some(f) if f.max_error <= EPSILON && f.rms <= 0.7 => end += 1,
                _ => break,
            }
        }
        let (a, b) = (vertices[i], vertices[end]);
        if let Some(fit) = fit_line(inner(&pts, a, b)) {
            // Extend the fitted line to the run's true end points.
            let line = fit.segment;
            let p0 = line.point_at(line.project(pts[a]));
            let p1 = line.point_at(line.project(pts[b]));
            if p0.distance(p1) > 0.5 {
                out.push(Primitive::Line(Segment::new(p0, p1)));
            }
        }
        i = end;
    }
    out
}

/// Samples of a run without the corner pixels at both ends.
fn inner(pts: &[Point], a: usize, b: usize) -> &[Point] {
    let trim = ((b - a) / 10).min(3);
    if b - a > 2 * trim + 2 { &pts[a + trim..=b - trim] } else { &pts[a..=b] }
}

/// Try to read an arc spanning several chords, starting at vertex `i`.
fn arc_from(pts: &[Point], vertices: &[usize], i: usize) -> Option<(usize, Arc)> {
    let chord = |k: usize| pts[vertices[k + 1]] - pts[vertices[k]];
    if i + 3 >= vertices.len() {
        return None;
    }
    let turn = |k: usize| chord(k).cross(chord(k + 1)).atan2(chord(k).dot(chord(k + 1)));
    let sign = turn(i).signum();
    let gentle = |t: f64| t * sign > 0.02 && t.abs() < 0.7;
    let mut end = i + 1;
    while end + 1 < vertices.len() && gentle(turn(end - 1)) {
        // Arc chords have comparable lengths; a long straight edge ends the run.
        let (l0, l1) = (chord(end - 1).length(), chord(end).length());
        if l1 > 3.0 * l0 + 6.0 || l0 > 3.0 * l1 + 6.0 {
            break;
        }
        end += 1;
    }
    while end >= i + 3 {
        let samples = &pts[vertices[i]..=vertices[end]];
        if let Some(c) = fit_circle(samples) {
            let total: f64 = (i..end - 1).map(turn).sum::<f64>().abs();
            if c.rms <= 0.75 && c.max_error <= 2.0 && c.radius >= 6.0 && total >= 0.35 {
                let (a, m, b) = (samples[0], samples[samples.len() / 2], samples[samples.len() - 1]);
                let on = |p: Point| c.center + (p - c.center).normalized() * c.radius;
                let arc = if a.distance(b) < 2.0 {
                    Arc::new(c.center, c.radius, 0.0, std::f64::consts::TAU)
                } else {
                    Arc::from_three_points(on(a), on(m), on(b))?
                };
                return Some((end, Arc { center: c.center, radius: c.radius, ..arc }));
            }
        }
        end -= 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digitize(pts: impl Iterator<Item = Point>) -> Vec<Point> {
        let mut v: Vec<Point> = pts.map(|p| Point::new(p.x.round(), p.y.round())).collect();
        v.dedup();
        v
    }

    #[test]
    fn quarter_circle_becomes_one_arc() {
        let pts = digitize((0..=200).map(|i| {
            let a = i as f64 / 200.0 * std::f64::consts::FRAC_PI_2;
            Point::new(100.0 + 80.0 * a.cos(), 100.0 + 80.0 * a.sin())
        }));
        let out = segment_path(&pts, false);
        assert!(matches!(out.as_slice(), [Primitive::Arc(a)] if (a.radius - 80.0).abs() < 1.5), "{out:?}");
    }

    #[test]
    fn right_angle_becomes_two_lines() {
        let pts = digitize(
            (0..=100).map(|i| Point::new(i as f64, 0.0)).chain((1..=60).map(|i| Point::new(100.0, i as f64))),
        );
        let out = segment_path(&pts, false);
        assert_eq!(out.len(), 2, "{out:?}");
        assert!(out.iter().all(|p| matches!(p, Primitive::Line(_))));
    }
}
