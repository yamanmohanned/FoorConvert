//! Polygon boolean operations (backed by `i_overlay`, MIT/Apache-2.0).

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;

use crate::{Point, Polygon, ring_area};

type Ring = Vec<[f64; 2]>;

fn to_ring(points: &[Point], ccw: bool) -> Ring {
    let mut r: Ring = points.iter().map(|p| [p.x, p.y]).collect();
    if (ring_area(points) >= 0.0) != ccw {
        r.reverse();
    }
    r
}

fn to_rings(polys: &[Polygon]) -> Vec<Ring> {
    let mut out = Vec::new();
    for p in polys {
        out.push(to_ring(&p.outer, true));
        out.extend(p.holes.iter().map(|h| to_ring(h, false)));
    }
    out
}

fn from_shapes(shapes: Vec<Vec<Ring>>) -> Vec<Polygon> {
    let pts = |r: &Ring| r.iter().map(|p| Point::new(p[0], p[1])).collect::<Vec<_>>();
    shapes
        .into_iter()
        .filter_map(|shape| {
            let mut it = shape.into_iter();
            let outer = pts(&it.next()?);
            Some(Polygon { outer, holes: it.map(|r| pts(&r)).collect() })
        })
        .collect()
}

fn run(subject: &[Polygon], clip: &[Polygon], rule: OverlayRule) -> Vec<Polygon> {
    let s = to_rings(subject);
    let c = to_rings(clip);
    from_shapes(s.overlay(&c, rule, FillRule::NonZero))
}

/// Union of all input polygons.
pub fn union(polys: &[Polygon]) -> Vec<Polygon> {
    if polys.is_empty() {
        return Vec::new();
    }
    run(polys, &[], OverlayRule::Subject)
}

/// `subject` minus `clip`.
pub fn difference(subject: &[Polygon], clip: &[Polygon]) -> Vec<Polygon> {
    if subject.is_empty() {
        return Vec::new();
    }
    if clip.is_empty() {
        return union(subject);
    }
    run(subject, clip, OverlayRule::Difference)
}

/// Intersection of `subject` and `clip`.
pub fn intersection(subject: &[Polygon], clip: &[Polygon]) -> Vec<Polygon> {
    if subject.is_empty() || clip.is_empty() {
        return Vec::new();
    }
    run(subject, clip, OverlayRule::Intersect)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, s: f64) -> Polygon {
        Polygon::simple(vec![Point::new(x, y), Point::new(x + s, y), Point::new(x + s, y + s), Point::new(x, y + s)])
    }

    #[test]
    fn union_and_difference_areas() {
        let u = union(&[square(0.0, 0.0, 10.0), square(5.0, 0.0, 10.0)]);
        assert_eq!(u.len(), 1);
        assert!((u[0].area() - 150.0).abs() < 1e-3);

        let d = difference(&[square(0.0, 0.0, 10.0)], &[square(2.0, 2.0, 2.0)]);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].holes.len(), 1);
        assert!((d[0].area() - 96.0).abs() < 1e-3);
    }
}
