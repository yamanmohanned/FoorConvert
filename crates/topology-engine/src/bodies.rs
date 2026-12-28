//! Drawable wall bodies with mitred corners.

use std::collections::HashMap;

use document_model::WallAxis;
use geometry_engine::{Point, Polygon, Segment, boolean};

use crate::WallDraft;

/// Outline of one wall, mitred where exactly one other wall ends at its end.
pub fn wall_outline(walls: &[WallDraft], i: usize, snap: f64) -> Polygon {
    let wall = &walls[i];
    let WallAxis::Line(s) = wall.axis else { return wall.axis.footprint(wall.thickness) };
    let h = wall.thickness / 2.0;
    let dir = s.direction();
    let n = dir.perp();
    // Corners in order: start-right, end-right, end-left, start-left.
    let mut corners = [s.a - n * h, s.b - n * h, s.b + n * h, s.a + n * h];
    for (end, far, right, left) in [(s.a, s.b, 0usize, 3usize), (s.b, s.a, 1, 2)] {
        let mut partners = walls
            .iter()
            .enumerate()
            .filter(|(j, o)| *j != i && (o.axis.start().distance(end) <= snap || o.axis.end().distance(end) <= snap));
        let (Some((_, other)), None) = (partners.next(), partners.next()) else { continue };
        let WallAxis::Line(o) = other.axis else { continue };
        let away_me = (far - end).normalized();
        let away_other = if o.a.distance(end) <= snap { o.direction() } else { -o.direction() };
        if away_me.cross(away_other).abs() < 0.17 {
            continue;
        }
        let oh = other.thickness / 2.0;
        for index in [right, left] {
            let side = if index == right { -1.0 } else { 1.0 };
            let offset = n * (side * h);
            // Faces turned toward the partner meet its inner face.
            let inner = offset.dot(away_other) > 0.0;
            let on = o.direction().perp();
            let toward_me = if on.dot(away_me) >= 0.0 { on } else { -on };
            let other_offset = toward_me * if inner { oh } else { -oh };
            let mine = Segment::new(end + offset, end + offset + dir);
            let theirs = Segment::new(end + other_offset, end + other_offset + o.direction());
            if let Some(x) = mine.line_intersection(&theirs)
                && x.point.distance(end) <= 4.0 * h.max(oh)
            {
                corners[index] = x.point;
            }
        }
    }
    Polygon::simple(corners.to_vec())
}

/// Union of all wall bodies with the given opening rectangles removed.
pub fn wall_bodies(walls: &[WallDraft], cuts: &[Polygon], snap: f64) -> Vec<Polygon> {
    let mut outlines: Vec<Polygon> = (0..walls.len()).map(|i| wall_outline(walls, i, snap)).collect();
    weld(&mut outlines);
    let mut result = boolean::difference(&boolean::union(&outlines), cuts);
    // The boolean engine works on a fixed grid; snap back coordinates that
    // should be exact and drop collinear vertices.
    for p in &mut result {
        simplify(&mut p.outer);
        for h in &mut p.holes {
            simplify(h);
        }
    }
    result
}

/// Corners computed separately for two walls differ in the last digits; make
/// them identical so the union leaves no seam between the walls.
fn weld(outlines: &mut [Polygon]) {
    const REACH: f64 = 1e-3;
    let cell = |p: Point| ((p.x / REACH).round() as i64, (p.y / REACH).round() as i64);
    let mut seen: HashMap<(i64, i64), Point> = HashMap::new();
    for p in outlines.iter_mut().flat_map(|o| o.outer.iter_mut()) {
        let (x, y) = cell(*p);
        let near = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
            .find_map(|key| seen.get(&key).filter(|q| q.distance(*p) <= REACH).copied());
        match near {
            Some(q) => *p = q,
            None => {
                seen.insert((x, y), *p);
            }
        }
    }
}

fn simplify(ring: &mut Vec<Point>) {
    let mut i = 0;
    while ring.len() > 3 && i < ring.len() {
        let n = ring.len();
        let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        if a.distance(b) < 1e-4 || Segment::new(a, c).distance_to(b) < 1e-4 {
            ring.remove(i);
        } else {
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(a: (f64, f64), b: (f64, f64)) -> WallDraft {
        WallDraft {
            axis: WallAxis::Line(Segment::new(Point::new(a.0, a.1), Point::new(b.0, b.1))),
            thickness: 10.0,
            confidence: 1.0,
        }
    }

    #[test]
    fn rectangle_of_walls_has_square_corners() {
        let walls = [
            wall((0.0, 0.0), (100.0, 0.0)),
            wall((100.0, 0.0), (100.0, 80.0)),
            wall((100.0, 80.0), (0.0, 80.0)),
            wall((0.0, 80.0), (0.0, 0.0)),
        ];
        let out = wall_bodies(&walls, &[], 1.0);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].outer.len(), 4, "{:?}", out[0].outer);
        assert_eq!(out[0].holes.len(), 1);
        assert!((out[0].area() - (110.0 * 90.0 - 90.0 * 70.0)).abs() < 0.05, "{}", out[0].area());
    }

    #[test]
    fn inexact_corners_leave_no_seam() {
        let (w, h) = (8000.0 / 3.0 * 3.000_000_4, 4800.0 + 1.0 / 7.0);
        let walls = [
            wall((0.1 / 3.0, 0.0), (w, 0.0)),
            wall((w, 0.000_01), (w, h)),
            wall((w, h), (0.0, h + 0.000_013)),
            wall((0.0, h), (0.1 / 3.0, 0.000_004)),
        ];
        let out = wall_bodies(&walls, &[], 1.0);
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0].holes.len(), 1);
    }

    #[test]
    fn diagonal_corner_is_mitred_without_spike() {
        let walls = [wall((0.0, 0.0), (100.0, 0.0)), wall((100.0, 0.0), (160.0, 60.0))];
        let out = wall_bodies(&walls, &[], 1.0);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].outer.len(), 6, "{:?}", out[0].outer);
    }
}
