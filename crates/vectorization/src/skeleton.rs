//! Zhang–Suen thinning and graph tracing of the resulting skeleton.

use geometry_engine::Point;
use image_processing::Mask;

/// Neighbour offsets P2..P9, clockwise from north.
const N8: [(isize, isize); 8] = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];

pub fn skeletonize(mask: &Mask) -> Mask {
    let mut m = mask.clone();
    let w = m.width;
    let mut active: Vec<usize> = (0..m.data.len()).filter(|&i| m.data[i]).collect();
    loop {
        let mut changed = false;
        for phase in 0..2 {
            let remove: Vec<usize> = active
                .iter()
                .copied()
                .filter(|&i| {
                    let (x, y) = ((i % w) as isize, (i / w) as isize);
                    let p: [bool; 8] = std::array::from_fn(|k| m.get(x + N8[k].0, y + N8[k].1));
                    let b = p.iter().filter(|&&v| v).count();
                    if !(2..=6).contains(&b) {
                        return false;
                    }
                    let a = (0..8).filter(|&k| !p[k] && p[(k + 1) % 8]).count();
                    if a != 1 {
                        return false;
                    }
                    let (n, e, s, west) = (p[0], p[2], p[4], p[6]);
                    if phase == 0 {
                        !(n && e && s) && !(e && s && west)
                    } else {
                        !(n && e && west) && !(n && s && west)
                    }
                })
                .collect();
            for &i in &remove {
                m.data[i] = false;
            }
            changed |= !remove.is_empty();
            active.retain(|&i| m.data[i]);
        }
        if !changed {
            return m;
        }
    }
}

/// Neighbours under m-adjacency: a diagonal step is used only when no
/// 4-connected route exists, which removes spurious triangles.
fn neighbours(m: &Mask, x: isize, y: isize) -> impl Iterator<Item = (isize, isize)> + '_ {
    N8.iter().filter_map(move |&(dx, dy)| {
        let (nx, ny) = (x + dx, y + dy);
        if !m.get(nx, ny) {
            return None;
        }
        if dx != 0 && dy != 0 && (m.get(x + dx, y) || m.get(x, y + dy)) {
            return None;
        }
        Some((nx, ny))
    })
}

/// Skeleton paths between end points and junctions, plus closed loops.
/// Points are pixel centres. The flag is true for loops.
pub fn trace_paths(skel: &Mask) -> Vec<(Vec<Point>, bool)> {
    let (w, h) = (skel.width, skel.height);
    let idx = |p: (isize, isize)| p.1 as usize * w + p.0 as usize;
    let mut degree = vec![0u8; w * h];
    for y in 0..h as isize {
        for x in 0..w as isize {
            if skel.get(x, y) {
                degree[idx((x, y))] = neighbours(skel, x, y).count() as u8;
            }
        }
    }
    let center = |p: (isize, isize)| Point::new(p.0 as f64 + 0.5, p.1 as f64 + 0.5);
    let mut used_edges = std::collections::HashSet::new();
    let edge = |a: usize, b: usize| (a.min(b), a.max(b));
    let mut paths = Vec::new();

    let walk =
        |start: (isize, isize), first: (isize, isize), used: &mut std::collections::HashSet<(usize, usize)>| {
            let mut path = vec![center(start)];
            let (mut prev, mut cur) = (start, first);
            used.insert(edge(idx(prev), idx(cur)));
            loop {
                path.push(center(cur));
                if degree[idx(cur)] != 2 || cur == start {
                    break;
                }
                let Some(next) =
                    neighbours(skel, cur.0, cur.1).find(|&n| n != prev && !used.contains(&edge(idx(cur), idx(n))))
                else {
                    break;
                };
                used.insert(edge(idx(cur), idx(next)));
                prev = cur;
                cur = next;
            }
            (path, cur == start)
        };

    for pass in 0..2 {
        for y in 0..h as isize {
            for x in 0..w as isize {
                if !skel.get(x, y) {
                    continue;
                }
                let d = neighbours(skel, x, y).count();
                // First nodes (ends and junctions), then what remains: loops.
                if d == 0 || (pass == 0 && d == 2) {
                    continue;
                }
                let firsts: Vec<_> = neighbours(skel, x, y).collect();
                for n in firsts {
                    if !used_edges.contains(&edge(idx((x, y)), idx(n))) {
                        paths.push(walk((x, y), n, &mut used_edges));
                    }
                }
            }
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thick_plus_sign_gives_four_arms() {
        let mut m = Mask::new(61, 61);
        for i in 5..56 {
            for o in 28..33 {
                m.set(i, o, true);
                m.set(o, i, true);
            }
        }
        let paths = trace_paths(&skeletonize(&m));
        let long = paths.iter().filter(|(p, _)| p.len() > 15).count();
        assert_eq!(long, 4, "{:?}", paths.iter().map(|p| p.0.len()).collect::<Vec<_>>());
    }
}
