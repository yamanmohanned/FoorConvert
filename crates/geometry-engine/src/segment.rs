use serde::{Deserialize, Serialize};

use crate::Point;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub a: Point,
    pub b: Point,
}

/// Intersection of two infinite lines given by segments.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineIntersection {
    pub point: Point,
    /// Parameter along the first segment (0 at `a`, 1 at `b`).
    pub t: f64,
    /// Parameter along the second segment.
    pub u: f64,
}

impl Segment {
    pub const fn new(a: Point, b: Point) -> Self {
        Self { a, b }
    }

    pub fn length(&self) -> f64 {
        self.a.distance(self.b)
    }

    pub fn direction(&self) -> Point {
        (self.b - self.a).normalized()
    }

    pub fn midpoint(&self) -> Point {
        self.a.midpoint(self.b)
    }

    /// Direction angle folded into `[0, π)`, for orientation comparisons.
    pub fn undirected_angle(&self) -> f64 {
        let a = self.direction().angle();
        let a = if a < 0.0 { a + std::f64::consts::PI } else { a };
        if a >= std::f64::consts::PI { 0.0 } else { a }
    }

    pub fn point_at(&self, t: f64) -> Point {
        self.a.lerp(self.b, t)
    }

    /// Parameter of the orthogonal projection of `p` onto the infinite line.
    pub fn project(&self, p: Point) -> f64 {
        let d = self.b - self.a;
        let len2 = d.dot(d);
        if len2 == 0.0 { 0.0 } else { (p - self.a).dot(d) / len2 }
    }

    /// Distance from `p` to the closed segment.
    pub fn distance_to(&self, p: Point) -> f64 {
        p.distance(self.point_at(self.project(p).clamp(0.0, 1.0)))
    }

    /// Unsigned distance from `p` to the infinite line.
    pub fn line_distance(&self, p: Point) -> f64 {
        self.direction().cross(p - self.a).abs()
    }

    /// Smallest angle between the two lines, in `[0, π/2]`.
    pub fn angle_between(&self, o: &Segment) -> f64 {
        let d = self.direction().dot(o.direction()).abs().min(1.0);
        d.acos()
    }

    pub fn line_intersection(&self, o: &Segment) -> Option<LineIntersection> {
        let r = self.b - self.a;
        let s = o.b - o.a;
        let denom = r.cross(s);
        if denom.abs() <= 1e-9 * r.length() * s.length() {
            return None;
        }
        let q = o.a - self.a;
        let t = q.cross(s) / denom;
        let u = q.cross(r) / denom;
        Some(LineIntersection { point: self.point_at(t), t, u })
    }

    /// Intersection point of the two closed segments.
    pub fn intersection(&self, o: &Segment) -> Option<Point> {
        let i = self.line_intersection(o)?;
        let e = 1e-9;
        ((-e..=1.0 + e).contains(&i.t) && (-e..=1.0 + e).contains(&i.u)).then_some(i.point)
    }

    /// Interval of `o` projected on this segment's line, in distance from `a`.
    pub fn projected_interval(&self, o: &Segment) -> (f64, f64) {
        let d = self.direction();
        let u = (o.a - self.a).dot(d);
        let v = (o.b - self.a).dot(d);
        (u.min(v), u.max(v))
    }

    /// Length of the overlap between this segment and the projection of `o`.
    pub fn overlap_length(&self, o: &Segment) -> f64 {
        let (lo, hi) = self.projected_interval(o);
        (hi.min(self.length()) - lo.max(0.0)).max(0.0)
    }
}
