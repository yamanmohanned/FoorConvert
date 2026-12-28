use geometry_engine::{Arc, BBox, Point, Segment, normalize_angle, ring_area, simplify_rdp};
use image_processing::Mask;

use crate::{
    ArcFace, Blob, Evidence, Face, Primitive, ThinLine, segment_path, skeletonize, stroke_stats, trace_contours,
    trace_paths,
};

#[derive(Clone, Copy, Debug)]
pub struct VectorizeOptions {
    /// Override for the minimum width of solid material, pixels.
    pub solid_min: Option<f64>,
}

#[allow(clippy::derivable_impls)]
impl Default for VectorizeOptions {
    fn default() -> Self {
        Self { solid_min: None }
    }
}

/// Extract geometric evidence from a binary ink mask.
pub fn vectorize_raster(ink: &Mask, options: VectorizeOptions) -> Evidence {
    let mut stroke = stroke_stats(ink);
    if let Some(s) = options.solid_min {
        stroke.solid_min = s.max(2.0);
    }
    let (w, h) = (ink.width, ink.height);

    // Solid material survives an opening wider than the linework.
    let radius = ((stroke.solid_min + 1.0) / 2.0 - 0.51) as f32;
    let mut solid = ink.open(radius);
    for (i, v) in solid.data.iter_mut().enumerate() {
        *v &= ink.data[i];
    }

    // Isolated small marks are glyphs, not linework.
    let glyph_max = (stroke.thin * 14.0).clamp(28.0, 72.0) as u32;
    let mut glyphs = Vec::new();
    let mut no_glyphs = ink.clone();
    for c in ink.components() {
        if c.width().max(c.height()) <= glyph_max {
            let solid_px = c.pixels.iter().filter(|&&(x, y)| solid.data[y as usize * w + x as usize]).count();
            // Compact filled squares and discs are column candidates, not text.
            let (short, long) = (c.width().min(c.height()) as f64, c.width().max(c.height()) as f64);
            let square = c.fill_ratio() > 0.85 && short >= stroke.solid_min;
            // A filled disc covers about 0.785 of its box.
            let disc = c.fill_ratio() > 0.72 && short >= 0.9 * long && short >= 2.0 * stroke.solid_min;
            if (square || disc) && solid_px * 10 > c.pixels.len() * 8 {
                continue;
            }
            glyphs.push((
                Point::new(f64::from(c.min_x), f64::from(c.min_y)),
                Point::new(f64::from(c.max_x + 1), f64::from(c.max_y + 1)),
            ));
            for &(x, y) in &c.pixels {
                no_glyphs.set(x as usize, y as usize, false);
                solid.set(x as usize, y as usize, false);
            }
        }
    }

    let mut faces = Vec::new();
    let mut arc_faces = Vec::new();
    let mut blobs = Vec::new();
    for ring in trace_contours(&solid) {
        let bbox = BBox::from_points(ring.iter().copied());
        let area = ring_area(&ring);
        // Positive area in image coordinates marks an outer boundary.
        let compact = area > 0.0
            && bbox.width().max(bbox.height()) <= 1.7 * bbox.width().min(bbox.height())
            && area >= 0.6 * bbox.width() * bbox.height()
            && bbox.width().max(bbox.height()) <= stroke.solid_min * 14.0;
        if compact {
            let keep = simplify_rdp(&ring, 1.3);
            blobs.push(Blob { outline: keep.iter().map(|&i| ring[i]).collect() });
            // A compact isolated mass is a column candidate, never a wall run.
            continue;
        }
        for p in segment_path(&ring, true) {
            match p {
                Primitive::Line(segment) => faces.push(Face { segment }),
                Primitive::Arc(arc) => {
                    // Solid is on the perp side of the direction of travel: for a
                    // loop going counter-clockwise (as data) that is the inside.
                    let solid_outward = !travels_ccw(&ring, &arc);
                    arc_faces.push(ArcFace { arc, solid_outward });
                }
            }
        }
    }

    // Linework: ink that is not solid material (with its anti-aliased fringe).
    let thin = no_glyphs.and_not(&solid.dilate(1.5));
    let mut lines = Vec::new();
    let mut arcs = Vec::new();
    for (path, closed) in trace_paths(&skeletonize(&thin)) {
        if path.len() < 3 {
            continue;
        }
        for p in segment_path(&path, closed) {
            match p {
                Primitive::Line(segment) if segment.length() >= 3.0 => {
                    lines.push(ThinLine { segment, width: stroke.thin })
                }
                Primitive::Arc(arc) => arcs.push(arc),
                _ => {}
            }
        }
    }
    let lines = merge_collinear(lines, 2.0 * stroke.thin + 3.0, stroke.thin.max(2.0));
    let arcs = merge_arcs(arcs, stroke.thin.max(2.0) + 1.5);

    Evidence { width: w, height: h, ink: ink.clone(), solid, faces, arc_faces, lines, arcs, blobs, glyphs, stroke }
}

/// Whether the loop passes along the arc counter-clockwise (increasing angle).
fn travels_ccw(ring: &[Point], arc: &Arc) -> bool {
    let n = ring.len();
    let near = |p: Point| (0..n).min_by(|&i, &j| ring[i].distance(p).total_cmp(&ring[j].distance(p))).unwrap_or(0);
    let i = near(arc.start_point());
    let ahead = ring[(i + (n / 50).clamp(2, 12)) % n];
    let turned = normalize_angle((ahead - arc.center).angle() - arc.start);
    turned < std::f64::consts::PI
}

/// Join segments that continue each other across junction breaks.
pub(crate) fn merge_collinear(mut lines: Vec<ThinLine>, max_gap: f64, max_offset: f64) -> Vec<ThinLine> {
    lines.sort_by(|a, b| b.segment.length().total_cmp(&a.segment.length()));
    let mut used = vec![false; lines.len()];
    let mut out: Vec<ThinLine> = Vec::new();
    for i in 0..lines.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut base = lines[i];
        loop {
            let mut grew = false;
            for j in i + 1..lines.len() {
                if used[j] {
                    continue;
                }
                let s = base.segment;
                let o = lines[j].segment;
                let min_len = s.length().min(o.length());
                let tol = if min_len < 12.0 { 0.2 } else { 0.05 };
                if s.angle_between(&o) > tol || s.line_distance(o.a) > max_offset || s.line_distance(o.b) > max_offset
                {
                    continue;
                }
                let (lo, hi) = s.projected_interval(&o);
                let len = s.length();
                if lo > len + max_gap || hi < -max_gap {
                    continue;
                }
                let d = s.direction();
                base.segment = Segment::new(s.a + d * lo.min(0.0), s.a + d * hi.max(len));
                used[j] = true;
                grew = true;
            }
            if !grew {
                break;
            }
        }
        out.push(base);
    }
    out
}

/// Join arc fragments that share a circle.
fn merge_arcs(mut arcs: Vec<Arc>, tol: f64) -> Vec<Arc> {
    arcs.sort_by(|a, b| b.length().total_cmp(&a.length()));
    let mut out: Vec<Arc> = Vec::new();
    'next: for a in arcs {
        for b in out.iter_mut() {
            let slack = tol + 0.04 * b.radius;
            if a.center.distance(b.center) > slack || (a.radius - b.radius).abs() > slack {
                continue;
            }
            // Angular gap between the two spans, allowing a few pixels.
            let gap = tol * 3.0 / b.radius;
            let start = normalize_angle(a.start - b.start);
            if start <= b.sweep + gap {
                b.sweep = b.sweep.max(start + a.sweep).min(std::f64::consts::TAU);
                continue 'next;
            }
            let back = normalize_angle(b.start - a.start);
            if back <= a.sweep + gap {
                b.sweep = a.sweep.max(back + b.sweep).min(std::f64::consts::TAU);
                b.start = a.start;
                continue 'next;
            }
        }
        out.push(a);
    }
    out
}
