//! Marching-squares boundary tracing. Output loops run with solid material on
//! the `direction.perp()` side, and their edges lie exactly on pixel borders.

use std::collections::HashMap;

use geometry_engine::Point;
use image_processing::Mask;

type Key = (i32, i32);

/// Closed boundary loops of `mask` in continuous pixel coordinates.
pub fn trace_contours(mask: &Mask) -> Vec<Vec<Point>> {
    // Keys are doubled coordinates so that edge midpoints stay integral.
    let mut next: HashMap<Key, Key> = HashMap::new();
    let mut starts: Vec<Key> = Vec::new();
    for y in -1..mask.height as isize {
        for x in -1..mask.width as isize {
            let case = u8::from(mask.get(x, y))
                | u8::from(mask.get(x + 1, y)) << 1
                | u8::from(mask.get(x + 1, y + 1)) << 2
                | u8::from(mask.get(x, y + 1)) << 3;
            if case == 0 || case == 15 {
                continue;
            }
            let (x2, y2) = (2 * x as i32, 2 * y as i32);
            let t = (x2 + 2, y2 + 1);
            let r = (x2 + 3, y2 + 2);
            let b = (x2 + 2, y2 + 3);
            let l = (x2 + 1, y2 + 2);
            let edges: &[(Key, Key)] = match case {
                1 => &[(t, l)],
                2 => &[(r, t)],
                3 => &[(r, l)],
                4 => &[(b, r)],
                5 => &[(t, r), (b, l)],
                6 => &[(b, t)],
                7 => &[(b, l)],
                8 => &[(l, b)],
                9 => &[(t, b)],
                10 => &[(l, t), (r, b)],
                11 => &[(r, b)],
                12 => &[(l, r)],
                13 => &[(t, r)],
                _ => &[(l, t)],
            };
            for &(from, to) in edges {
                next.insert(from, to);
                starts.push(from);
            }
        }
    }
    let mut loops = Vec::new();
    for start in starts {
        let Some(mut to) = next.remove(&start) else { continue };
        let mut ring = vec![point(start)];
        while to != start {
            ring.push(point(to));
            match next.remove(&to) {
                Some(n) => to = n,
                None => break,
            }
        }
        if ring.len() >= 4 {
            loops.push(ring);
        }
    }
    loops
}

fn point(k: Key) -> Point {
    Point::new(f64::from(k.0) / 2.0, f64::from(k.1) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geometry_engine::ring_area;

    #[test]
    fn rectangle_contour_lies_on_pixel_borders() {
        let mut m = Mask::new(30, 20);
        for y in 5..11 {
            for x in 4..24 {
                m.set(x, y, true);
            }
        }
        let loops = trace_contours(&m);
        assert_eq!(loops.len(), 1);
        let b = geometry_engine::BBox::from_points(loops[0].iter().copied());
        assert_eq!((b.min.x, b.min.y, b.max.x, b.max.y), (4.0, 5.0, 24.0, 11.0));
        // Solid on the perp side means positive shoelace area in y-down data.
        assert!((ring_area(&loops[0]) - 119.5).abs() < 1.0, "{}", ring_area(&loops[0]));
    }

    #[test]
    fn diagonal_pixels_form_one_loop() {
        let mut m = Mask::new(8, 8);
        m.set(2, 2, true);
        m.set(3, 3, true);
        assert_eq!(trace_contours(&m).len(), 1);
    }
}
