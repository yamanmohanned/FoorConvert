//! Rooms are the faces of the planar graph formed by wall axes, reduced by the
//! wall bodies to give the net floor area.

use std::collections::{BTreeMap, HashSet};

use document_model::WallAxis;
use geometry_engine::{Point, Polygon, Segment, boolean, ring_area};

use crate::WallDraft;

#[derive(Clone, Debug)]
pub struct Room {
    pub outline: Polygon,
}

/// Interior faces (counter-clockwise rings) of an arrangement of segments.
pub fn planar_faces(segments: &[Segment], snap: f64) -> Vec<Vec<Point>> {
    // Split every segment where others cross or touch it.
    let mut cuts: Vec<Vec<f64>> = segments.iter().map(|_| vec![0.0, 1.0]).collect();
    let mut order: Vec<usize> = (0..segments.len()).collect();
    let min_x = |i: usize| segments[i].a.x.min(segments[i].b.x);
    let max_x = |i: usize| segments[i].a.x.max(segments[i].b.x);
    order.sort_by(|&i, &j| min_x(i).total_cmp(&min_x(j)));
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if min_x(j) > max_x(i) + snap {
                break;
            }
            let (s, o) = (segments[i], segments[j]);
            if let Some(x) = s.line_intersection(&o) {
                let (es, eo) = (snap / s.length().max(1e-9), snap / o.length().max(1e-9));
                if (-es..=1.0 + es).contains(&x.t) && (-eo..=1.0 + eo).contains(&x.u) {
                    cuts[i].push(x.t.clamp(0.0, 1.0));
                    cuts[j].push(x.u.clamp(0.0, 1.0));
                }
            } else {
                // Parallel: split at the other segment's ends when collinear.
                for (a, b, idx) in [(s, o, i), (o, s, j)] {
                    for p in [b.a, b.b] {
                        let t = a.project(p);
                        if (0.0..=1.0).contains(&t) && a.line_distance(p) <= snap {
                            cuts[idx].push(t);
                        }
                    }
                }
            }
        }
    }

    // Merge nearby points into graph nodes using a hash grid.
    let cell = snap.max(1e-6);
    let mut grid: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    let mut nodes: Vec<Point> = Vec::new();
    let mut node = |p: Point, nodes: &mut Vec<Point>| -> usize {
        let key = ((p.x / cell).floor() as i64, (p.y / cell).floor() as i64);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(ids) = grid.get(&(key.0 + dx, key.1 + dy))
                    && let Some(&id) = ids.iter().find(|&&id| nodes[id].distance(p) <= snap)
                {
                    return id;
                }
            }
        }
        nodes.push(p);
        grid.entry(key).or_default().push(nodes.len() - 1);
        nodes.len() - 1
    };
    let mut edges: HashSet<(usize, usize)> = HashSet::new();
    for (s, ts) in segments.iter().zip(&mut cuts) {
        ts.sort_by(f64::total_cmp);
        let ids: Vec<usize> = ts.iter().map(|&t| node(s.point_at(t), &mut nodes)).collect();
        for w in ids.windows(2) {
            if w[0] != w[1] {
                edges.insert((w[0].min(w[1]), w[0].max(w[1])));
            }
        }
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut sorted: Vec<_> = edges.into_iter().collect();
    sorted.sort_unstable();
    for (a, b) in sorted {
        adj[a].push(b);
        adj[b].push(a);
    }
    // Dangling edges bound no face.
    let mut queue: Vec<usize> = (0..nodes.len()).filter(|&n| adj[n].len() == 1).collect();
    while let Some(n) = queue.pop() {
        if let Some(m) = adj[n].pop() {
            adj[m].retain(|&x| x != n);
            if adj[m].len() == 1 {
                queue.push(m);
            }
        }
    }
    for (n, list) in adj.iter_mut().enumerate() {
        list.sort_by(|&a, &b| (nodes[a] - nodes[n]).angle().total_cmp(&(nodes[b] - nodes[n]).angle()));
    }

    let mut used: HashSet<(usize, usize)> = HashSet::new();
    let mut faces = Vec::new();
    for start in 0..nodes.len() {
        for &first in &adj[start] {
            if used.contains(&(start, first)) {
                continue;
            }
            let (mut u, mut v) = (start, first);
            let mut ring = Vec::new();
            while used.insert((u, v)) {
                ring.push(nodes[u]);
                // Turn as far clockwise as possible from the way we came.
                let list = &adj[v];
                let back = list.iter().position(|&x| x == u).expect("edges are symmetric");
                let next = list[(back + list.len() - 1) % list.len()];
                u = v;
                v = next;
            }
            if ring.len() >= 3 && ring_area(&ring) > snap * snap {
                faces.push(ring);
            }
        }
    }
    faces
}

/// Net floor polygons enclosed by walls.
pub fn find_rooms(walls: &[WallDraft], snap: f64) -> Vec<Room> {
    let mut segments = Vec::new();
    let mut bodies = Vec::new();
    let mut thickness = 0.0f64;
    for w in walls {
        thickness += w.thickness / walls.len() as f64;
        match w.axis {
            WallAxis::Line(s) => segments.push(s),
            WallAxis::Arc(a) => segments.extend(a.chords(0.5)),
        }
        bodies.push(w.axis.footprint(w.thickness));
    }
    if segments.is_empty() {
        return Vec::new();
    }
    let solid = boolean::union(&bodies);
    // Smaller areas are cavities between walls, not rooms.
    let min_area = (5.0 * thickness).powi(2);
    let mut rooms = Vec::new();
    for face in planar_faces(&segments, snap) {
        let pieces = boolean::difference(&[Polygon::simple(face)], &solid);
        rooms.extend(pieces.into_iter().filter(|p| p.area() >= min_area).map(|outline| Room { outline }));
    }
    rooms.sort_by(|a, b| {
        let (ca, cb) = (a.outline.bbox().center(), b.outline.bbox().center());
        cb.y.total_cmp(&ca.y).then(ca.x.total_cmp(&cb.x))
    });
    rooms
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(x0: f64, y0: f64, x1: f64, y1: f64) -> WallDraft {
        WallDraft {
            axis: WallAxis::Line(Segment::new(Point::new(x0, y0), Point::new(x1, y1))),
            thickness: 10.0,
            confidence: 1.0,
        }
    }

    #[test]
    fn two_rooms_with_net_area() {
        let walls = [
            wall(0.0, 0.0, 400.0, 0.0),
            wall(400.0, 0.0, 400.0, 200.0),
            wall(400.0, 200.0, 0.0, 200.0),
            wall(0.0, 200.0, 0.0, 0.0),
            wall(150.0, 0.0, 150.0, 200.0),
            // A dangling stub must not create or break a room.
            wall(300.0, 0.0, 300.0, 80.0),
        ];
        let rooms = find_rooms(&walls, 2.0);
        let areas: Vec<f64> = rooms.iter().map(|r| r.outline.area()).collect();
        assert_eq!(areas.len(), 2, "{areas:?}");
        assert!((areas[0] - 140.0 * 190.0).abs() < 1.0, "{areas:?}");
        assert!((areas[1] - (240.0 * 190.0 - 10.0 * 75.0)).abs() < 1.0, "{areas:?}");
    }
}
