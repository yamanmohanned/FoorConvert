//! Columns, stairs and text regions.

use document_model::{ColumnShape, WallAxis};
use geometry_engine::{Point, Segment, fit_circle, point_in_ring, ring_area, ring_centroid};
use topology_engine::WallDraft;

use crate::PlanEvidence;
use crate::openings::Opening;

pub(crate) fn columns(
    plan: &mut PlanEvidence,
    walls: &mut Vec<WallDraft>,
    openings: &mut [Opening],
    typical: f64,
) -> Vec<(ColumnShape, f64)> {
    let mut out: Vec<(ColumnShape, f64)> = Vec::new();
    for blob in &plan.blobs {
        let ring = &blob.outline;
        let c = ring_centroid(ring);
        let area = ring_area(ring).abs();
        let size = area.sqrt();
        if size < 0.6 * typical || size > 10.0 * typical {
            continue;
        }
        if walls.iter().any(|w| point_in_ring(c, &w.axis.footprint(w.thickness).outer)) {
            continue;
        }
        // Dense samples along the outline for a circle test.
        let samples: Vec<Point> = (0..ring.len())
            .flat_map(|i| {
                let s = Segment::new(ring[i], ring[(i + 1) % ring.len()]);
                let n = (s.length() / 2.0).ceil().max(1.0) as usize;
                (0..n).map(move |k| s.point_at(k as f64 / n as f64))
            })
            .collect();
        // Filled material lying almost wholly on walls is wall, for example
        // the L-shaped block left at a corner between two windows.
        let on_walls = samples
            .iter()
            .filter(|&&p| walls.iter().any(|w| w.axis.distance_to(p) <= w.thickness / 2.0 + 0.15 * typical))
            .count();
        if on_walls * 10 > samples.len() * 8 {
            continue;
        }
        let round = fit_circle(&samples).filter(|f| {
            f.rms < 0.05 * f.radius + 0.4
                && (std::f64::consts::PI * f.radius * f.radius - area).abs() < 0.12 * area
                && ring.len() > 6
        });
        match round {
            Some(f) => out.push((ColumnShape::Round { center: f.center, radius: f.radius }, 0.85)),
            None => out.push((ColumnShape::Polygon { points: ring.clone() }, 0.8)),
        }
    }

    // Isolated stubs shorter than they are thick are columns, not walls.
    let isolated: Vec<bool> = (0..walls.len())
        .map(|i| {
            let w = &walls[i];
            w.axis.length() <= 1.7 * w.thickness
                && !openings.iter().any(|o| o.wall == i)
                && walls.iter().enumerate().all(|(j, o)| {
                    i == j
                        || [w.axis.start(), w.axis.end()]
                            .iter()
                            .all(|&p| o.axis.distance_to(p) > o.thickness / 2.0 + 0.3 * w.thickness)
                })
        })
        .collect();
    let mut remap = Vec::with_capacity(walls.len());
    let mut kept = 0;
    for (i, w) in walls.iter().enumerate() {
        remap.push(kept);
        if isolated[i] {
            if let WallAxis::Line(_) = w.axis {
                out.push((ColumnShape::Polygon { points: w.axis.footprint(w.thickness).outer }, 0.6));
            }
        } else {
            kept += 1;
        }
    }
    let mut i = 0;
    walls.retain(|_| {
        i += 1;
        !isolated[i - 1]
    });
    for o in openings {
        o.wall = remap[o.wall];
    }
    out
}

/// Mark linework that merely redraws wall faces, caps or hatching.
pub(crate) fn consume_wall_linework(plan: &mut PlanEvidence, walls: &[WallDraft]) {
    for (i, l) in plan.lines.iter().enumerate() {
        if plan.line_used[i] {
            continue;
        }
        let s = l.segment;
        let explained = walls.iter().any(|w| {
            let margin = w.thickness / 2.0 + 3.0;
            let ends = [s.a, s.midpoint(), s.b];
            ends.iter().all(|&p| w.axis.distance_to(p) <= margin)
                || (s.length() <= w.thickness * 1.3 + 4.0
                    && ends.iter().all(|&p| w.axis.distance_to(p) <= w.thickness))
        });
        if explained {
            plan.line_used[i] = true;
        }
    }
    for (i, a) in plan.arcs.iter().enumerate() {
        let explained = walls
            .iter()
            .any(|w| (0..=4).all(|k| w.axis.distance_to(a.point_at(k as f64 / 4.0)) <= w.thickness / 2.0 + 2.5));
        if explained {
            plan.arc_used[i] = true;
        }
    }
}

const MIN_TREADS: usize = 5;

/// Runs of equally spaced parallel lines. They are found before walls so that
/// neighbouring treads are never read as double-line walls.
pub(crate) fn stairs(plan: &mut PlanEvidence) -> Vec<Vec<Segment>> {
    let min_step = 3.0 * plan.stroke_thin.max(2.0);
    let max_step = 0.1 * plan.width.max(plan.height);
    let mut idx: Vec<usize> =
        (0..plan.lines.len()).filter(|&i| plan.lines[i].segment.length() >= 1.5 * min_step).collect();
    idx.sort_by(|&a, &b| plan.lines[b].segment.length().total_cmp(&plan.lines[a].segment.length()));
    let mut taken = vec![false; plan.lines.len()];
    let mut out = Vec::new();
    for &seed in &idx {
        if taken[seed] {
            continue;
        }
        let base = plan.lines[seed].segment;
        let n = base.direction().perp();
        // Lines that look like treads of the same flight, by offset.
        let mut group: Vec<(f64, usize)> = idx
            .iter()
            .copied()
            .filter(|&j| {
                let o = plan.lines[j].segment;
                !taken[j]
                    && base.angle_between(&o) < 0.04
                    && (o.length() / base.length()) > 0.8
                    && base.overlap_length(&o) >= 0.8 * o.length()
            })
            .map(|j| ((plan.lines[j].segment.midpoint() - base.a).dot(n), j))
            .collect();
        group.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut k = 0;
        while k + 1 < group.len() {
            let step = group[k + 1].0 - group[k].0;
            let mut end = k + 1;
            while end + 1 < group.len() && ((group[end + 1].0 - group[end].0) - step).abs() <= 0.2 * step + 1.5 {
                end += 1;
            }
            let length = plan.lines[group[k].1].segment.length();
            let plausible = step >= min_step && step <= max_step && (1.5..=12.0).contains(&(length / step));
            if end - k + 1 >= MIN_TREADS && plausible {
                let treads = group[k..=end].iter().map(|&(_, j)| plan.lines[j].segment).collect();
                for &(_, j) in &group[k..=end] {
                    taken[j] = true;
                    plan.line_used[j] = true;
                }
                out.push(treads);
                k = end + 1;
            } else {
                k += 1;
            }
        }
    }
    out
}

/// Number of glyph clusters (words or labels).
pub(crate) fn text_regions(plan: &PlanEvidence) -> usize {
    let mut boxes = plan.glyphs.clone();
    boxes.retain(|(a, b)| b.y - a.y >= 5.0);
    boxes.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let mut clusters: Vec<(Point, Point, usize)> = Vec::new();
    for (a, b) in boxes {
        let h = b.y - a.y;
        let joined = clusters.iter_mut().find(|c| a.x - c.1.x <= h && b.y >= c.0.y && a.y <= c.1.y);
        match joined {
            Some(c) => {
                c.0 = Point::new(c.0.x.min(a.x), c.0.y.min(a.y));
                c.1 = Point::new(c.1.x.max(b.x), c.1.y.max(b.y));
                c.2 += 1;
            }
            None => clusters.push((a, b, 1)),
        }
    }
    clusters.iter().filter(|c| c.2 >= 2).count()
}
