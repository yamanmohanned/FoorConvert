use serde::{Deserialize, Serialize};

use crate::{Point, Segment};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BBox {
    pub min: Point,
    pub max: Point,
}

impl BBox {
    pub fn empty() -> Self {
        Self { min: Point::new(f64::INFINITY, f64::INFINITY), max: Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY) }
    }

    pub fn from_points<I: IntoIterator<Item = Point>>(points: I) -> Self {
        let mut b = Self::empty();
        for p in points {
            b.include(p);
        }
        b
    }

    pub fn include(&mut self, p: Point) {
        self.min = Point::new(self.min.x.min(p.x), self.min.y.min(p.y));
        self.max = Point::new(self.max.x.max(p.x), self.max.y.max(p.y));
    }

    pub fn union(&mut self, o: BBox) {
        if !o.is_empty() {
            self.include(o.min);
            self.include(o.max);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y
    }

    pub fn expanded(&self, m: f64) -> BBox {
        BBox { min: self.min - Point::new(m, m), max: self.max + Point::new(m, m) }
    }

    pub fn width(&self) -> f64 {
        (self.max.x - self.min.x).max(0.0)
    }

    pub fn height(&self) -> f64 {
        (self.max.y - self.min.y).max(0.0)
    }

    pub fn center(&self) -> Point {
        self.min.midpoint(self.max)
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }

    pub fn intersects(&self, o: &BBox) -> bool {
        self.min.x <= o.max.x && self.max.x >= o.min.x && self.min.y <= o.max.y && self.max.y >= o.min.y
    }
}

/// Signed area of a closed ring; positive for counter-clockwise order.
pub fn ring_area(ring: &[Point]) -> f64 {
    if ring.len() < 3 {
        return 0.0;
    }
    let origin = ring[0];
    let mut acc = 0.0;
    for i in 0..ring.len() {
        acc += (ring[i] - origin).cross(ring[(i + 1) % ring.len()] - origin);
    }
    acc / 2.0
}

pub fn ring_centroid(ring: &[Point]) -> Point {
    let area = ring_area(ring);
    if area.abs() < 1e-12 {
        let n = ring.len().max(1) as f64;
        return ring.iter().fold(Point::ZERO, |a, &b| a + b) / n;
    }
    let origin = ring[0];
    let mut acc = Point::ZERO;
    for i in 0..ring.len() {
        let p = ring[i] - origin;
        let q = ring[(i + 1) % ring.len()] - origin;
        acc = acc + (p + q) * p.cross(q);
    }
    origin + acc / (6.0 * area)
}

/// Even-odd point containment test.
pub fn point_in_ring(p: Point, ring: &[Point]) -> bool {
    let mut inside = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + n - 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

/// True when no two non-adjacent edges of the ring touch or cross.
pub fn ring_is_simple(ring: &[Point]) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let edges: Vec<Segment> = (0..n).map(|i| Segment::new(ring[i], ring[(i + 1) % n])).collect();
    // Sweep over edges sorted by min x to avoid the full quadratic test.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| edges[i].a.x.min(edges[i].b.x).total_cmp(&edges[j].a.x.min(edges[j].b.x)));
    for (k, &i) in order.iter().enumerate() {
        let max_x = edges[i].a.x.max(edges[i].b.x);
        for &j in &order[k + 1..] {
            if edges[j].a.x.min(edges[j].b.x) > max_x {
                break;
            }
            let adjacent = (i + 1) % n == j || (j + 1) % n == i;
            if !adjacent && edges[i].intersection(&edges[j]).is_some() {
                return false;
            }
        }
    }
    true
}

/// A polygon with optional holes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Polygon {
    pub outer: Vec<Point>,
    #[serde(default)]
    pub holes: Vec<Vec<Point>>,
}

impl Polygon {
    pub fn simple(outer: Vec<Point>) -> Self {
        Self { outer, holes: Vec::new() }
    }

    pub fn area(&self) -> f64 {
        ring_area(&self.outer).abs() - self.holes.iter().map(|h| ring_area(h).abs()).sum::<f64>()
    }

    pub fn contains(&self, p: Point) -> bool {
        point_in_ring(p, &self.outer) && !self.holes.iter().any(|h| point_in_ring(p, h))
    }

    pub fn bbox(&self) -> BBox {
        BBox::from_points(self.outer.iter().copied())
    }

    /// A point guaranteed to lie inside, preferring the centroid.
    pub fn interior_point(&self) -> Option<Point> {
        let c = ring_centroid(&self.outer);
        if self.contains(c) {
            return Some(c);
        }
        // Midpoint of the widest interior span on the horizontal through the centroid.
        let mut xs: Vec<f64> = Vec::new();
        for ring in std::iter::once(&self.outer).chain(self.holes.iter()) {
            let n = ring.len();
            for i in 0..n {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                if (a.y > c.y) != (b.y > c.y) {
                    xs.push(a.x + (b.x - a.x) * (c.y - a.y) / (b.y - a.y));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        xs.as_chunks::<2>()
            .0
            .iter()
            .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
            .map(|s| Point::new((s[0] + s[1]) / 2.0, c.y))
    }
}
