use document_model::WallAxis;
use geometry_engine::{Segment, Tolerances};

use crate::WallDraft;

/// If `b` continues `a` on the same line, the distance between them along that
/// line (negative when they overlap).
pub fn collinear_gap(a: &WallDraft, b: &WallDraft, tol: &Tolerances) -> Option<f64> {
    let (WallAxis::Line(s), WallAxis::Line(o)) = (a.axis, b.axis) else { return None };
    let (long, short) = if s.length() >= o.length() { (s, o) } else { (o, s) };
    let t = a.thickness.max(b.thickness);
    if (a.thickness - b.thickness).abs() > 0.3 * t + 2.0 {
        return None;
    }
    // Short stubs have imprecise directions, so judge by lateral offset.
    let angle = if short.length() < 3.0 * t { tol.angle_parallel * 3.0 } else { tol.angle_parallel };
    if long.angle_between(&short) > angle
        || long.line_distance(short.a) > tol.collinear_offset
        || long.line_distance(short.b) > tol.collinear_offset
    {
        return None;
    }
    let (lo, hi) = long.projected_interval(&short);
    Some((lo - long.length()).max(-hi))
}

/// The segment spanning both walls, on the length-weighted common axis.
pub fn merged_segment(a: &Segment, b: &Segment) -> Segment {
    let (long, short) = if a.length() >= b.length() { (*a, *b) } else { (*b, *a) };
    let (wl, ws) = (long.length(), short.length());
    let d = long.direction();
    let n = d.perp();
    let offset = (short.midpoint() - long.a).dot(n) * ws / (wl + ws).max(1e-9);
    let base = long.a + n * offset;
    let (lo, hi) = long.projected_interval(&short);
    Segment::new(base + d * lo.min(0.0), base + d * hi.max(wl))
}

/// Merge walls that overlap or are separated by at most `bridge(a, b)` units.
/// Returns, for every input index, the output index it ended up in.
pub fn merge_collinear_walls(
    walls: &mut Vec<WallDraft>,
    tol: &Tolerances,
    bridge: &dyn Fn(&WallDraft, &WallDraft, f64) -> bool,
) -> Vec<usize> {
    let mut slots: Vec<Option<WallDraft>> = walls.iter().copied().map(Some).collect();
    let mut owner: Vec<usize> = (0..slots.len()).collect();
    loop {
        let mut changed = false;
        for i in 0..slots.len() {
            let Some(mut a) = slots[i] else { continue };
            for j in 0..slots.len() {
                if i == j {
                    continue;
                }
                let Some(b) = slots[j] else { continue };
                let Some(gap) = collinear_gap(&a, &b, tol) else { continue };
                if gap > 0.0 && !bridge(&a, &b, gap) {
                    continue;
                }
                let (WallAxis::Line(s), WallAxis::Line(o)) = (a.axis, b.axis) else { continue };
                let (la, lb) = (s.length(), o.length());
                a.thickness = (a.thickness * la + b.thickness * lb) / (la + lb);
                a.confidence = (a.confidence * la + b.confidence * lb) / (la + lb);
                a.axis = WallAxis::Line(merged_segment(&s, &o));
                slots[j] = None;
                for o in owner.iter_mut().filter(|o| **o == j) {
                    *o = i;
                }
                changed = true;
            }
            slots[i] = Some(a);
        }
        if !changed {
            break;
        }
    }
    let mut remap = vec![0; slots.len()];
    walls.clear();
    for (i, s) in slots.iter().enumerate() {
        if let Some(w) = s {
            remap[i] = walls.len();
            walls.push(*w);
        }
    }
    owner.iter().map(|&o| remap[o]).collect()
}
