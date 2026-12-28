use crate::{Point, Segment};

#[derive(Clone, Copy, Debug)]
pub struct FittedLine {
    /// Segment spanning the projections of the extreme samples.
    pub segment: Segment,
    pub rms: f64,
    pub max_error: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct FittedCircle {
    pub center: Point,
    pub radius: f64,
    pub rms: f64,
    pub max_error: f64,
}

/// Total least squares line fit.
pub fn fit_line(points: &[Point]) -> Option<FittedLine> {
    if points.len() < 2 {
        return None;
    }
    let n = points.len() as f64;
    let c = points.iter().fold(Point::ZERO, |a, &b| a + b) / n;
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for p in points {
        let d = *p - c;
        sxx += d.x * d.x;
        syy += d.y * d.y;
        sxy += d.x * d.y;
    }
    let theta = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let dir = Point::from_angle(theta);
    let (mut lo, mut hi, mut sq, mut max) = (f64::INFINITY, f64::NEG_INFINITY, 0.0, 0.0f64);
    for p in points {
        let d = *p - c;
        let t = d.dot(dir);
        lo = lo.min(t);
        hi = hi.max(t);
        let e = dir.cross(d).abs();
        sq += e * e;
        max = max.max(e);
    }
    // Keep the direction of travel of the input samples.
    if (points[points.len() - 1] - points[0]).dot(dir) < 0.0 {
        std::mem::swap(&mut lo, &mut hi);
    }
    Some(FittedLine { segment: Segment::new(c + dir * lo, c + dir * hi), rms: (sq / n).sqrt(), max_error: max })
}

/// Algebraic (Kåsa) circle fit refined by Gauss–Newton on geometric distance.
pub fn fit_circle(points: &[Point]) -> Option<FittedCircle> {
    if points.len() < 3 {
        return None;
    }
    let n = points.len() as f64;
    let mean = points.iter().fold(Point::ZERO, |a, &b| a + b) / n;
    let (mut suu, mut svv, mut suv, mut suuu, mut svvv, mut suvv, mut svuu) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in points {
        let u = p.x - mean.x;
        let v = p.y - mean.y;
        suu += u * u;
        svv += v * v;
        suv += u * v;
        suuu += u * u * u;
        svvv += v * v * v;
        suvv += u * v * v;
        svuu += v * u * u;
    }
    let det = suu * svv - suv * suv;
    if det.abs() < 1e-9 * (suu + svv).powi(2).max(1e-300) {
        return None;
    }
    let bu = 0.5 * (suuu + suvv);
    let bv = 0.5 * (svvv + svuu);
    let uc = (bu * svv - bv * suv) / det;
    let vc = (bv * suu - bu * suv) / det;
    let mut center = Point::new(uc + mean.x, vc + mean.y);
    let mut radius = (uc * uc + vc * vc + (suu + svv) / n).sqrt();

    for _ in 0..10 {
        // Minimise Σ (|p − c| − r)².
        let mut jtj = [[0.0f64; 3]; 3];
        let mut jtr = [0.0f64; 3];
        for p in points {
            let d = *p - center;
            let dist = d.length();
            if dist < 1e-12 {
                continue;
            }
            let j = [-d.x / dist, -d.y / dist, -1.0];
            let res = dist - radius;
            for r in 0..3 {
                jtr[r] += j[r] * res;
                for c in 0..3 {
                    jtj[r][c] += j[r] * j[c];
                }
            }
        }
        let Some(delta) = solve3(jtj, [-jtr[0], -jtr[1], -jtr[2]]) else { break };
        center = center + Point::new(delta[0], delta[1]);
        radius += delta[2];
        if delta.iter().all(|d| d.abs() < 1e-9) {
            break;
        }
    }
    if !(radius.is_finite() && radius > 0.0 && center.is_finite()) {
        return None;
    }
    let (mut sq, mut max) = (0.0, 0.0f64);
    for p in points {
        let e = (p.distance(center) - radius).abs();
        sq += e * e;
        max = max.max(e);
    }
    Some(FittedCircle { center, radius, rms: (sq / n).sqrt(), max_error: max })
}

pub(crate) fn solve3(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    for col in 0..3 {
        let pivot = (col..3).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..3 {
            let f = a[row][col] / a[col][col];
            for k in col..3 {
                a[row][k] -= f * a[col][k];
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = [0.0; 3];
    for row in (0..3).rev() {
        let s: f64 = (row + 1..3).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - s) / a[row][row];
    }
    Some(x)
}

/// Ramer–Douglas–Peucker simplification; returns the indices of kept points.
pub fn simplify_rdp(points: &[Point], epsilon: f64) -> Vec<usize> {
    let n = points.len();
    if n < 3 {
        return (0..n).collect();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((i, j)) = stack.pop() {
        if j <= i + 1 {
            continue;
        }
        let chord = Segment::new(points[i], points[j]);
        let (mut best, mut dist) = (i, -1.0);
        for k in i + 1..j {
            let d = chord.distance_to(points[k]);
            if d > dist {
                best = k;
                dist = d;
            }
        }
        if dist > epsilon {
            keep[best] = true;
            stack.push((i, best));
            stack.push((best, j));
        }
    }
    (0..n).filter(|&i| keep[i]).collect()
}
