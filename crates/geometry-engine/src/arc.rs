use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::{Point, Segment};

/// Fold an angle into `[0, 2π)`.
pub fn normalize_angle(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r >= TAU { 0.0 } else { r }
}

/// Circular arc traversed counter-clockwise from `start` through `sweep` radians.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Arc {
    pub center: Point,
    pub radius: f64,
    pub start: f64,
    pub sweep: f64,
}

impl Arc {
    pub fn new(center: Point, radius: f64, start: f64, sweep: f64) -> Self {
        Self { center, radius, start: normalize_angle(start), sweep: sweep.clamp(0.0, TAU) }
    }

    pub fn point_at_angle(&self, angle: f64) -> Point {
        self.center + Point::from_angle(angle) * self.radius
    }

    pub fn point_at(&self, t: f64) -> Point {
        self.point_at_angle(self.start + self.sweep * t)
    }

    pub fn start_point(&self) -> Point {
        self.point_at(0.0)
    }

    pub fn end_point(&self) -> Point {
        self.point_at(1.0)
    }

    pub fn mid_point(&self) -> Point {
        self.point_at(0.5)
    }

    pub fn end_angle(&self) -> f64 {
        normalize_angle(self.start + self.sweep)
    }

    pub fn length(&self) -> f64 {
        self.radius * self.sweep
    }

    pub fn contains_angle(&self, angle: f64) -> bool {
        normalize_angle(angle - self.start) <= self.sweep + 1e-9
    }

    pub fn distance_to(&self, p: Point) -> f64 {
        let v = p - self.center;
        if self.contains_angle(v.angle()) {
            (v.length() - self.radius).abs()
        } else {
            p.distance(self.start_point()).min(p.distance(self.end_point()))
        }
    }

    /// Number of chords needed to keep the sagitta below `max_error`.
    pub fn segment_count(&self, max_error: f64) -> usize {
        if self.radius <= max_error {
            return 4;
        }
        let step = 2.0 * (1.0 - max_error / self.radius).acos();
        ((self.sweep / step).ceil() as usize).clamp(2, 2048)
    }

    pub fn tessellate(&self, max_error: f64) -> Vec<Point> {
        let n = self.segment_count(max_error);
        (0..=n).map(|i| self.point_at(i as f64 / n as f64)).collect()
    }

    pub fn chords(&self, max_error: f64) -> Vec<Segment> {
        self.tessellate(max_error).windows(2).map(|w| Segment::new(w[0], w[1])).collect()
    }

    /// Arc through three points, traversing start → mid → end.
    pub fn from_three_points(start: Point, mid: Point, end: Point) -> Option<Arc> {
        let d = 2.0 * (start.x * (mid.y - end.y) + mid.x * (end.y - start.y) + end.x * (start.y - mid.y));
        if d.abs() < 1e-9 {
            return None;
        }
        let sq = |p: Point| p.x * p.x + p.y * p.y;
        let (s, m, e) = (sq(start), sq(mid), sq(end));
        let center = Point::new(
            (s * (mid.y - end.y) + m * (end.y - start.y) + e * (start.y - mid.y)) / d,
            (s * (end.x - mid.x) + m * (start.x - end.x) + e * (mid.x - start.x)) / d,
        );
        let radius = center.distance(start);
        let a0 = (start - center).angle();
        let am = (mid - center).angle();
        let a1 = (end - center).angle();
        let ccw_sweep = normalize_angle(a1 - a0);
        if normalize_angle(am - a0) <= ccw_sweep {
            Some(Arc::new(center, radius, a0, ccw_sweep))
        } else {
            Some(Arc::new(center, radius, a1, TAU - ccw_sweep))
        }
    }
}
