//! Corrections for photographed sheets: blanking what surrounds the paper, and
//! undoing the camera's angle using the drawing's own right angles.

use geometry_engine::{Homography, Point};
use image::{GrayImage, imageops};
use rayon::prelude::*;

use crate::Mask;

/// Blank whatever surrounds a sheet of paper photographed against a darker
/// background. Returns `None` when the image does not look like that.
pub fn remove_surroundings(gray: &GrayImage) -> Option<GrayImage> {
    let (w, h) = gray.dimensions();
    let factor = w.max(h).div_ceil(400).max(1);
    let (sw, sh) = (w / factor, h / factor);
    if sw < 32 || sh < 32 {
        return None;
    }
    // Wipe the linework, so that the threshold falls between paper and surround
    // and not between ink and paper.
    let small = without_strokes(&imageops::thumbnail(gray, sw, sh));
    let level = crate::preprocess::otsu_level(&small);
    let (sw, sh) = (sw as usize, sh as usize);
    let bright = Mask { width: sw, height: sh, data: small.as_raw().iter().map(|&v| v > level).collect() };

    // The sheet is the largest bright area; thin table highlights are dropped.
    let sheet = bright.open(2.0).components().into_iter().max_by_key(|c| c.pixels.len())?;
    let mut inside = Mask::new(sw, sh);
    for &(x, y) in &sheet.pixels {
        inside.set(x as usize, y as usize, true);
    }
    fill_holes(&mut inside);

    let mean = |of: &dyn Fn(usize) -> bool| {
        let (sum, n) =
            (0..sw * sh).filter(|&i| of(i)).fold((0u64, 0u64), |(s, n), i| (s + u64::from(small.as_raw()[i]), n + 1));
        (sum as f64 / n.max(1) as f64, n)
    };
    let (paper, area) = mean(&|i| inside.data[i]);
    let (surround, _) = mean(&|i| !inside.data[i]);
    let share = area as f64 / (sw * sh) as f64;
    // The surround is darker than the sheet, reaches the frame and holds no
    // paper-white areas: on a tightly cropped scan, what lies outside one room
    // includes other rooms.
    let border: Vec<usize> =
        (0..sw).flat_map(|x| [x, (sh - 1) * sw + x]).chain((0..sh).flat_map(|y| [y * sw, y * sw + sw - 1])).collect();
    let outside_on_border = border.iter().filter(|&&i| !inside.data[i]).count() as f64 / border.len() as f64;
    let white = (paper - 12.0).max(f64::from(level));
    let white_outside = (0..sw * sh).filter(|&i| !inside.data[i] && f64::from(small.as_raw()[i]) >= white).count();
    let white_share = white_outside as f64 / ((sw * sh) as u64 - area).max(1) as f64;
    if !(0.2..0.99).contains(&share) || paper - surround < 30.0 || outside_on_border < 0.2 || white_share > 0.05 {
        return None;
    }
    // A sheet ends in a sharp edge. A shadow across a page does not.
    if sharp_share(&inside, small.as_raw()) < 0.7 {
        return None;
    }

    // Stay just inside the paper: its edge casts a shadow.
    let inside = inside.erode(1.5);
    let fill = image::Luma([paper.round() as u8]);
    let mut out = gray.clone();
    for (x, y, p) in out.enumerate_pixels_mut() {
        let (cx, cy) = (((x / factor) as usize).min(sw - 1), ((y / factor) as usize).min(sh - 1));
        if !inside.data[cy * sw + cx] {
            *p = fill;
        }
    }
    Some(out)
}

/// Grey-level closing: dark marks narrower than the window disappear, broad
/// areas and their edges stay where they are.
fn without_strokes(image: &GrayImage) -> GrayImage {
    const REACH: i64 = 3;
    let (w, h) = (i64::from(image.width()), i64::from(image.height()));
    let pass = |src: &[u8], pick: fn(u8, u8) -> u8| {
        let mut out = src.to_vec();
        // Along rows, then along columns.
        for (step_x, step_y) in [(1, 0), (0, 1)] {
            let from = out.clone();
            for y in 0..h {
                for x in 0..w {
                    let at = |d: i64| {
                        from[((y + d * step_y).clamp(0, h - 1) * w + (x + d * step_x).clamp(0, w - 1)) as usize]
                    };
                    out[(y * w + x) as usize] = (-REACH..=REACH).map(at).fold(at(0), pick);
                }
            }
        }
        out
    };
    let closed = pass(&pass(image.as_raw(), u8::max), u8::min);
    GrayImage::from_raw(image.width(), image.height(), closed).expect("same size")
}

/// Fraction of the area's edge, away from the frame, where the brightness
/// drops at once.
fn sharp_share(area: &Mask, gray: &[u8]) -> f64 {
    const STEP: isize = 3;
    let (w, h) = (area.width as isize, area.height as isize);
    let at = |x: isize, y: isize| f64::from(gray[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize]);
    let (mut edge, mut sharp) = (0u32, 0u32);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            if !area.get(x, y) {
                continue;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                if !area.get(x + dx, y + dy) {
                    edge += 1;
                    let drop = at(x - STEP * dx, y - STEP * dy) - at(x + STEP * dx, y + STEP * dy);
                    sharp += u32::from(drop >= 22.0);
                }
            }
        }
    }
    f64::from(sharp) / f64::from(edge.max(1))
}

/// Mark everything not reachable from the frame as inside.
fn fill_holes(mask: &mut Mask) {
    let (w, h) = (mask.width, mask.height);
    let mut outside = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w)
        .flat_map(|x| [x, (h - 1) * w + x])
        .chain((0..h).flat_map(|y| [y * w, y * w + w - 1]))
        .filter(|&i| !mask.data[i])
        .collect();
    stack.iter().for_each(|&i| outside[i] = true);
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        let next =
            [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
        for j in next.into_iter().flatten() {
            if !mask.data[j] && !outside[j] {
                outside[j] = true;
                stack.push(j);
            }
        }
    }
    mask.data.iter_mut().zip(outside).for_each(|(m, o)| *m = !o);
}

/// One family of the drawing's lines: nearly level, or nearly upright. Its
/// lines meet in a vanishing point described by a slope and a convergence.
#[derive(Clone, Copy, Debug)]
struct Family {
    slope: f64,
    convergence: f64,
}

/// Edge points of one family as (along, across), centred and in units of half
/// the longer side.
type Points = Vec<(f64, f64)>;

/// Concentration of the points once the family's lines are made parallel: the
/// sum of squared bin counts of their offsets.
fn sharpness(points: &Points, f: Family, bin: f64) -> f64 {
    let bins = (4.0 / bin) as usize + 2;
    let mut histogram = vec![0.0f32; bins];
    for &(along, across) in points {
        let offset = (across - f.slope * along) / (1.0 + f.convergence * along);
        let at = (offset + 2.0) / bin;
        if at >= 0.0 && at < (bins - 1) as f64 {
            let (i, t) = (at as usize, at.fract() as f32);
            histogram[i] += 1.0 - t;
            histogram[i + 1] += t;
        }
    }
    histogram.iter().map(|&n| f64::from(n) * f64::from(n)).sum()
}

/// The best slope and convergence, and how much sharper they make the family
/// than a rotation alone would.
fn fit(points: &Points, pixel: f64) -> (Family, f64) {
    const SLOPE_STEP: f64 = 0.01;
    const CONVERGENCE_STEP: f64 = 0.02;
    const CONVERGENCE_MAX: i32 = 15;
    let coarse = 5.0 * pixel;
    let best_of = |candidates: Vec<Family>, bin: f64| {
        candidates
            .into_par_iter()
            .map(|f| (sharpness(points, f, bin), f))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(Family { slope: 0.0, convergence: 0.0 }, |(_, f)| f)
    };
    let search = |convergences: i32| {
        let grid = (-27..=27)
            .flat_map(|i| {
                (-convergences..=convergences).map(move |j| Family {
                    slope: f64::from(i) * SLOPE_STEP,
                    convergence: f64::from(j) * CONVERGENCE_STEP,
                })
            })
            .collect();
        let mut best = best_of(grid, coarse);
        let (mut ds, mut dc) = (SLOPE_STEP, CONVERGENCE_STEP);
        for bin in [3.0 * pixel, 2.0 * pixel, pixel, pixel] {
            ds /= 2.0;
            dc /= 2.0;
            let around = (-2..=2)
                .flat_map(|i| {
                    let reach = if convergences == 0 { 0 } else { 2 };
                    (-reach..=reach).map(move |j| Family {
                        slope: best.slope + f64::from(i) * ds,
                        convergence: best.convergence + f64::from(j) * dc,
                    })
                })
                .collect();
            best = best_of(around, bin);
        }
        best
    };
    let tilted = search(CONVERGENCE_MAX);
    let turned = search(0);
    let gain = sharpness(points, tilted, pixel) / sharpness(points, turned, pixel).max(1.0);
    (tilted, gain)
}

/// Edge pixels of near-level and near-upright strokes.
fn edge_points(gray: &GrayImage) -> (Points, Points, f64) {
    let (w, h) = gray.dimensions();
    let longest = w.max(h);
    let factor = longest.div_ceil(1600).max(1);
    let small = if factor > 1 { imageops::thumbnail(gray, w / factor, h / factor) } else { gray.clone() };
    let (w, h) = (small.width() as usize, small.height() as usize);
    let half = w.max(h) as f64 / 2.0;
    let raw = small.as_raw();
    let (mut level, mut upright) = (Points::new(), Points::new());
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let p = |dx: usize, dy: usize| i32::from(raw[(y + dy - 1) * w + x + dx - 1]);
            let gx = p(2, 0) + 2 * p(2, 1) + p(2, 2) - p(0, 0) - 2 * p(0, 1) - p(0, 2);
            let gy = p(0, 2) + 2 * p(1, 2) + p(2, 2) - p(0, 0) - 2 * p(1, 0) - p(2, 0);
            if gx.abs().max(gy.abs()) < 160 {
                continue;
            }
            let at = ((x as f64 + 0.5 - w as f64 / 2.0) / half, (y as f64 + 0.5 - h as f64 / 2.0) / half);
            if gy.abs() > 2 * gx.abs() {
                level.push(at);
            } else if gx.abs() > 2 * gy.abs() {
                upright.push((at.1, at.0));
            }
        }
    }
    for points in [&mut level, &mut upright] {
        if points.len() > 25_000 {
            let k = points.len() / 25_000 + 1;
            *points = points.iter().copied().step_by(k).collect();
        }
    }
    (level, upright, 1.0 / half)
}

/// Transform that squares up a drawing photographed at an angle, with the size
/// of the result. `None` when the lines are already parallel, so that scans are
/// left to plain deskewing.
pub fn estimate_perspective(gray: &GrayImage, photographed: bool) -> Option<(Homography, u32, u32)> {
    let (level, upright, pixel) = edge_points(gray);
    if level.len() < 200 || upright.len() < 200 {
        return None;
    }
    let (h, gain_h) = fit(&level, pixel);
    let (v, gain_v) = fit(&upright, pixel);
    let convergence = h.convergence.abs().max(v.convergence.abs());
    // For level lines the slope is dy/dx, for upright ones dx/dy: a rotation
    // gives opposite values, anything else is shear from the viewing angle.
    let shear = (h.slope.atan() + v.slope.atan()).to_degrees().abs();
    let gain = gain_h.max(gain_v);
    // An image already known to be a photograph needs far less persuading than
    // one that may as well be a flat scan of a building with odd angles.
    let tilted = if photographed {
        (convergence >= 0.004 && gain >= 1.01) || shear >= 0.35
    } else {
        (convergence >= 0.008 || shear >= 0.4) && gain >= 1.15 && gain_h + gain_v >= 2.15
    };
    if !tilted {
        return None;
    }

    // In coordinates centred on the image, in units of half the longer side.
    let (theta, k, phi, m) = (h.slope, h.convergence, v.slope, v.convergence);
    let det = 1.0 - theta * phi;
    let flatten = Homography([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [(k - theta * m) / det, (m - k * phi) / det, 1.0]]);
    // Right angles fix the focal length; otherwise assume an ordinary lens.
    let focal2 = -(theta + phi) / (k * m);
    let focal = if focal2.is_finite() && (1.4..36.0).contains(&focal2) { focal2.sqrt() } else { 2.4 };
    // Lengths along both axes as on the paper.
    let along = (1.0 + theta * theta + (k * focal).powi(2)).sqrt();
    let across = (1.0 + phi * phi + (m * focal).powi(2)).sqrt();
    let square = Homography([
        [along / det, -along * phi / det, 0.0],
        [-across * theta / det, across / det, 0.0],
        [0.0, 0.0, 1.0],
    ]);

    let (w, h) = (f64::from(gray.width()), f64::from(gray.height()));
    let half = w.max(h) / 2.0;
    let centred = Homography::translation(-w / 2.0, -h / 2.0).then(&Homography::scale(1.0 / half, 1.0 / half));
    let transform = centred.then(&flatten).then(&square).then(&Homography::scale(half, half));
    let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| transform.apply(Point::new(x, y)));
    let fold = |f: fn(f64, f64) -> f64, from: f64, of: fn(&Point) -> f64| corners.iter().map(of).fold(from, f);
    let (left, right) = (fold(f64::min, f64::MAX, |p| p.x), fold(f64::max, f64::MIN, |p| p.x));
    let (top, bottom) = (fold(f64::min, f64::MAX, |p| p.y), fold(f64::max, f64::MIN, |p| p.y));
    let (width, height) = ((right - left).round(), (bottom - top).round());
    if !(width >= 16.0 && height >= 16.0 && width <= 2.0 * w.max(h) && height <= 2.0 * w.max(h)) {
        return None;
    }
    Some((transform.then(&Homography::translation(-left, -top)), width as u32, height as u32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    /// A grid of dark lines on paper.
    fn grid() -> GrayImage {
        GrayImage::from_fn(900, 700, |x, y| {
            let on = |v: u32, from: u32, step: u32| v >= from && (v - from) % step < 3;
            let inside = (100..800).contains(&x) && (100..600).contains(&y);
            Luma([if inside && (on(x, 100, 139) || on(y, 100, 124)) { 0 } else { 245 }])
        })
    }

    fn photographed(src: &GrayImage, quad: [Point; 4]) -> (GrayImage, Homography) {
        let (w, h) = (f64::from(src.width()), f64::from(src.height()));
        let flat = [Point::new(0.0, 0.0), Point::new(w, 0.0), Point::new(w, h), Point::new(0.0, h)];
        let to_photo = Homography::from_quad(flat, quad).expect("quad");
        let back = to_photo.inverse().expect("invertible");
        (crate::warp(src, &back, src.width(), src.height()), to_photo)
    }

    #[test]
    fn a_tilted_drawing_is_squared_up() {
        let quad =
            [Point::new(60.0, 40.0), Point::new(860.0, 75.0), Point::new(890.0, 660.0), Point::new(20.0, 690.0)];
        let (photo, to_photo) = photographed(&grid(), quad);
        let (fix, ..) = estimate_perspective(&photo, false).expect("perspective found");
        let total = to_photo.then(&fix);
        // Ends of a level and of an upright grid line end up level and upright.
        for y in [100.0, 596.0] {
            let (a, b) = (total.apply(Point::new(100.0, y)), total.apply(Point::new(800.0, y)));
            assert!((a.y - b.y).abs() < 3.0, "level line: {a:?} {b:?}");
        }
        for x in [100.0, 795.0] {
            let (a, b) = (total.apply(Point::new(x, 100.0)), total.apply(Point::new(x, 600.0)));
            assert!((a.x - b.x).abs() < 3.0, "upright line: {a:?} {b:?}");
        }
    }

    #[test]
    fn a_flat_or_merely_rotated_drawing_is_left_alone() {
        assert!(estimate_perspective(&grid(), false).is_none());
        let turned = Homography::translation(-450.0, -350.0)
            .then(&Homography::rotation(0.05))
            .then(&Homography::translation(450.0, 350.0));
        let image = crate::warp(&grid(), &turned.inverse().expect("invertible"), 900, 700);
        assert!(estimate_perspective(&image, true).is_none());
    }

    #[test]
    fn walls_that_are_angled_by_design_are_not_bent_square() {
        // A wing at twelve degrees to the rest, and a fan of radial walls.
        let mut plan = grid();
        let mut draw = |from: (f64, f64), to: (f64, f64)| {
            for i in 0..=1500 {
                let t = f64::from(i) / 1500.0;
                let (x, y) = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    plan.put_pixel(x as u32 + dx, y as u32 + dy, Luma([0]));
                }
            }
        };
        let (s, c) = 12f64.to_radians().sin_cos();
        for k in 0..4 {
            let o = f64::from(k) * 40.0;
            draw((500.0 - s * o, 380.0 + c * o), (500.0 - s * o + 280.0 * c, 380.0 + c * o + 280.0 * s));
        }
        for photographed in [false, true] {
            assert!(estimate_perspective(&plan, photographed).is_none(), "angled wing");
        }
        let mut draw = |angle: f64| {
            let (s, c) = angle.to_radians().sin_cos();
            for i in 0..=1500 {
                let r = 150.0 + f64::from(i) * 0.2;
                let (x, y) = (450.0 + r * s, 680.0 - r * c);
                plan.put_pixel(x as u32, y as u32, Luma([0]));
                plan.put_pixel(x as u32 + 1, y as u32, Luma([0]));
            }
        };
        [-14.0, -7.0, 7.0, 14.0].into_iter().for_each(&mut draw);
        for photographed in [false, true] {
            assert!(estimate_perspective(&plan, photographed).is_none(), "radial walls beside square ones");
        }
    }

    #[test]
    fn a_dark_table_around_the_sheet_is_blanked() {
        let mut photo = GrayImage::from_pixel(800, 600, Luma([70]));
        for y in 60..540 {
            for x in 90..700 {
                photo.put_pixel(x, y, Luma([if (200..205).contains(&y) { 20 } else { 235 }]));
            }
        }
        let out = remove_surroundings(&photo).expect("sheet found");
        assert!(out.get_pixel(10, 10).0[0] > 220);
        assert!(out.get_pixel(400, 202).0[0] < 40, "the drawing is kept");
        // A scan has no surround to remove.
        assert!(remove_surroundings(&grid()).is_none());
    }

    #[test]
    fn a_tightly_cropped_plan_is_not_taken_for_a_sheet_on_a_table() {
        // Thick walls at the very edge of the image and between rooms.
        let plan = GrayImage::from_fn(800, 600, |x, y| {
            let wall = !(40..760).contains(&x) || !(40..560).contains(&y) || (480..520).contains(&x);
            Luma([if wall { 15 } else { 245 }])
        });
        assert!(remove_surroundings(&plan).is_none());
    }
}
