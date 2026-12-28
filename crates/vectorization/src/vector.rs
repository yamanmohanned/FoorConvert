//! Evidence from native PDF paths. Geometry comes straight from the file; a
//! raster of the same page is used only for ink support checks.

use geometry_engine::{BBox, Point, Polygon, Segment, boolean, simplify_rdp};
use image_processing::Mask;
use pdf_import::{PaintedPath, VectorPage};

use crate::raster::merge_collinear;
use crate::{ArcFace, Blob, Evidence, Face, Primitive, StrokeStats, ThinLine, segment_path};

/// Lightness above which paint is treated as paper.
const WHITE: f64 = 0.9;

fn densify(points: &[Point], closed: bool) -> Vec<Point> {
    let mut out = Vec::new();
    let n = points.len();
    let edges = if closed { n } else { n.saturating_sub(1) };
    for i in 0..edges {
        let s = Segment::new(points[i], points[(i + 1) % n]);
        let k = s.length().ceil().clamp(1.0, 20_000.0) as usize;
        out.extend((0..k).map(|j| s.point_at(j as f64 / k as f64)));
    }
    if !closed && n > 0 {
        out.push(points[n - 1]);
    }
    out
}

/// Filled, non-white regions after painting white areas over them.
fn solid_regions(paths: &[PaintedPath]) -> Vec<Polygon> {
    let mut solid: Vec<Polygon> = Vec::new();
    let mut pending: Vec<Polygon> = Vec::new();
    for path in paths.iter().filter(|p| p.filled) {
        let polys = path.subpaths.iter().filter(|s| s.0.len() >= 3).map(|s| Polygon::simple(s.0.clone()));
        if path.lightness <= WHITE {
            pending.extend(polys);
        } else {
            let holes: Vec<Polygon> = polys.collect();
            if holes.is_empty() {
                continue;
            }
            solid.extend(std::mem::take(&mut pending));
            solid = boolean::difference(&solid, &holes);
        }
    }
    solid.extend(pending);
    boolean::union(&solid)
}

/// Scanline even-odd fill of polygons with holes.
fn fill(mask: &mut Mask, polygon: &Polygon) {
    let rings: Vec<&Vec<Point>> = std::iter::once(&polygon.outer).chain(polygon.holes.iter()).collect();
    let b = polygon.bbox();
    let y0 = b.min.y.floor().max(0.0) as usize;
    let y1 = (b.max.y.ceil().max(0.0) as usize).min(mask.height);
    for y in y0..y1 {
        let yc = y as f64 + 0.5;
        let mut xs = Vec::new();
        for ring in &rings {
            for i in 0..ring.len() {
                let (a, c) = (ring[i], ring[(i + 1) % ring.len()]);
                if (a.y > yc) != (c.y > yc) {
                    xs.push(a.x + (c.x - a.x) * (yc - a.y) / (c.y - a.y));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for span in xs.as_chunks::<2>().0 {
            let start = (span[0] - 0.5).ceil().max(0.0) as usize;
            let end = ((span[1] - 0.5).floor() + 1.0).max(0.0) as usize;
            for x in start..end.min(mask.width) {
                mask.set(x, y, true);
            }
        }
    }
}

/// Evidence from a page extracted at the working resolution. `ink` is the
/// thresholded render of the same page.
pub fn from_vectors(page: &VectorPage, ink: &Mask) -> Evidence {
    let mut widths: Vec<(f64, f64)> = page
        .paths
        .iter()
        .filter(|p| p.lightness <= WHITE)
        .filter_map(|p| {
            p.stroke_width.map(|w| {
                let len: f64 =
                    p.subpaths.iter().map(|s| s.0.windows(2).map(|x| x[0].distance(x[1])).sum::<f64>()).sum();
                (w, len)
            })
        })
        .collect();
    widths.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half: f64 = widths.iter().map(|w| w.1).sum::<f64>() / 2.0;
    let mut acc = 0.0;
    let thin = widths
        .iter()
        .find(|w| {
            acc += w.1;
            acc >= half
        })
        .map_or(1.5, |w| w.0)
        .clamp(1.0, 8.0);
    let stroke = StrokeStats { thin, solid_min: (1.6 * thin + 2.0).clamp(5.0, 16.0) };

    let mut faces = Vec::new();
    let mut arc_faces = Vec::new();
    let mut blobs = Vec::new();
    let mut lines = Vec::new();
    let mut arcs = Vec::new();
    let mut solid = Mask::new(ink.width, ink.height);

    let mut add_thin = |points: &[Point], closed: bool, width: f64, lines: &mut Vec<ThinLine>| {
        for p in segment_path(&densify(points, closed), false) {
            match p {
                Primitive::Line(segment) if segment.length() >= 2.0 => lines.push(ThinLine { segment, width }),
                Primitive::Arc(a) => arcs.push(a),
                _ => {}
            }
        }
    };

    for region in solid_regions(&page.paths) {
        let perimeter: f64 = std::iter::once(&region.outer)
            .chain(region.holes.iter())
            .map(|r| (0..r.len()).map(|i| r[i].distance(r[(i + 1) % r.len()])).sum::<f64>())
            .sum();
        // Mean width of the shape; slivers are lines drawn as fills.
        let mean_width = 2.0 * region.area() / perimeter.max(1e-9);
        if mean_width < stroke.solid_min * 0.6 {
            add_thin(&region.outer, true, thin, &mut lines);
            continue;
        }
        fill(&mut solid, &region);
        let b = region.bbox();
        if region.holes.is_empty()
            && b.width().max(b.height()) <= 1.7 * b.width().min(b.height())
            && region.area() >= 0.6 * b.width() * b.height()
            && b.width().max(b.height()) <= stroke.solid_min * 14.0
        {
            let keep = simplify_rdp(&densify(&region.outer, true), 1.0);
            let dense = densify(&region.outer, true);
            blobs.push(Blob { outline: keep.iter().map(|&i| dense[i]).collect() });
            continue;
        }
        for (ring, is_hole) in std::iter::once((&region.outer, false)).chain(region.holes.iter().map(|h| (h, true))) {
            let mut ring = ring.clone();
            // Faces run with the solid on their perpendicular side: positive
            // shoelace area for outer rings, negative for holes.
            if (geometry_engine::ring_area(&ring) > 0.0) == is_hole {
                ring.reverse();
            }
            for p in segment_path(&densify(&ring, true), true) {
                match p {
                    Primitive::Line(segment) => faces.push(Face { segment }),
                    Primitive::Arc(arc) => {
                        // Solid lies outward when a point just outside the arc is inside the region.
                        let probe = arc.center + (arc.mid_point() - arc.center).normalized() * (arc.radius + 2.0);
                        arc_faces.push(ArcFace { arc, solid_outward: region.contains(probe) });
                    }
                }
            }
        }
    }

    for path in page.paths.iter().filter(|p| p.lightness <= WHITE && !p.filled) {
        let Some(width) = path.stroke_width else { continue };
        for (points, closed) in &path.subpaths {
            if width >= stroke.solid_min {
                // A heavy stroke is a wall body: expose both of its faces.
                let dense = densify(points, *closed);
                for p in segment_path(&dense, false) {
                    if let Primitive::Line(s) = p {
                        let n = s.direction().perp() * (width / 2.0);
                        let left = Segment::new(s.a - n, s.b - n);
                        let right = Segment::new(s.b + n, s.a + n);
                        faces.push(Face { segment: left });
                        faces.push(Face { segment: right });
                        fill(&mut solid, &Polygon::simple(vec![left.a, left.b, right.a, right.b]));
                    }
                }
            } else {
                add_thin(points, *closed, width, &mut lines);
            }
        }
    }

    let ink = ink.or(&solid);
    let lines = merge_collinear(lines, thin + 2.0, 1.0);
    let glyphs = page
        .texts
        .iter()
        .map(|t| {
            let b = BBox::from_points([t.origin, t.end, t.origin - Point::new(0.0, t.size * 0.75)]);
            (b.min, b.max)
        })
        .collect();
    Evidence {
        width: ink.width,
        height: ink.height,
        ink,
        solid,
        faces,
        arc_faces,
        lines,
        arcs,
        blobs,
        glyphs,
        stroke,
    }
}
