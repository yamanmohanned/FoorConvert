use std::sync::atomic::{AtomicUsize, Ordering};

use document_model::{PreprocessParams, Threshold};
use geometry_engine::{BBox, Homography, Point};
use image::GrayImage;

use crate::warp::warp_onto;
use crate::{Mask, photo, warp};

/// Result of applying a preprocessing recipe.
pub struct Preprocessed {
    /// Cleaned grayscale working image.
    pub gray: GrayImage,
    /// Binary ink mask of the working image.
    pub ink: Mask,
    /// Source pixels → working pixels.
    pub source_to_working: Homography,
    /// Rotation applied by automatic deskew, degrees clockwise.
    pub deskew_deg: f64,
    pub notes: Vec<String>,
}

const MAX_DESKEW_DEG: f64 = 15.0;

/// Apply the recipe. The source image is never modified.
pub fn preprocess(source: &GrayImage, params: &PreprocessParams) -> Preprocessed {
    let mut notes = Vec::new();
    let (mut gray, mut transform) = quarter_turn(source, params.quarter_turns);

    if let Some(quad) = params.perspective {
        let mapped = quad.map(|p| transform.apply(p));
        if let Some((img, h)) = correct_perspective(&gray, mapped) {
            gray = img;
            transform = transform.then(&h);
        } else {
            notes.push("Perspective corners are degenerate; correction skipped.".into());
        }
    }

    let mut straightened = false;
    // What rotation and correction add around the page.
    let mut margin = 255;
    if params.correct_photo && params.perspective.is_none() {
        let surroundings = photo::remove_surroundings(&gray);
        let photographed = surroundings.is_some();
        if let Some(img) = surroundings {
            gray = img;
            notes.push("Removed the surroundings of the sheet.".into());
        }
        margin = typical_level(&gray);
        if let Some((h, width, height)) = photo::estimate_perspective(&gray, photographed)
            && let Some(inverse) = h.inverse()
        {
            // The margin takes the tone of the paper, so that its edge is not
            // mistaken for a line.
            gray = warp_onto(&gray, &inverse, width, height, margin);
            transform = transform.then(&h);
            straightened = true;
            notes.push("Corrected the camera angle. Check lengths against a known dimension.".into());
        }
    }

    let mut rotation = params.rotation_deg;
    let mut deskew = 0.0;
    if params.auto_deskew && params.perspective.is_none() && !straightened {
        let probe = if rotation != 0.0 { rotate(&gray, rotation, margin).0 } else { gray.clone() };
        let skew = estimate_skew(&probe);
        if skew.abs() >= 0.08 {
            deskew = -skew;
            rotation += deskew;
            notes.push(format!("Deskewed by {deskew:.2}°."));
        }
    }
    if rotation.abs() > 1e-9 {
        let (img, h) = rotate(&gray, rotation, margin);
        gray = img;
        transform = transform.then(&h);
    }

    if let Some(c) = params.crop {
        let x = c.x.min(gray.width().saturating_sub(1));
        let y = c.y.min(gray.height().saturating_sub(1));
        let w = c.width.clamp(1, gray.width() - x);
        let h = c.height.clamp(1, gray.height() - y);
        gray = image::imageops::crop_imm(&gray, x, y, w, h).to_image();
        transform = transform.then(&Homography::translation(-f64::from(x), -f64::from(y)));
    }

    let gray = enhance(gray, params);

    let mut ink = binarize(&gray, params.threshold);
    if params.fill_hatching {
        let (filled, regions) = fill_hatching(&ink);
        if regions > 0 {
            notes.push(format!("Read {regions} hatched regions as solid."));
            ink = filled;
        }
    }
    if params.close_gaps_px > 0 {
        ink = ink.close(params.close_gaps_px as f32 / 2.0 + 0.5);
    }
    if params.min_component_px > 1 {
        for c in ink.components() {
            if (c.pixels.len() as u32) < params.min_component_px {
                for (x, y) in c.pixels {
                    ink.set(x as usize, y as usize, false);
                }
            }
        }
    }

    Preprocessed { gray, ink, source_to_working: transform, deskew_deg: deskew, notes }
}

/// The changes of tone, which move nothing.
fn enhance(mut gray: GrayImage, params: &PreprocessParams) -> GrayImage {
    if params.normalize_background {
        gray = normalize_background(&gray);
    }
    if params.enhance_contrast {
        stretch_contrast(&mut gray);
    }
    if params.denoise {
        gray = median3(&gray);
    }
    if let Some(level) = params.remove_light_background {
        for p in gray.pixels_mut() {
            if p.0[0] >= level {
                p.0[0] = 255;
            }
        }
    }
    gray
}

/// The working image of an earlier conversion, placed by the transform that
/// conversion recorded. Nothing about the placement is estimated again: a later
/// version could estimate differently, and the image would no longer lie under
/// its geometry. `None` if the record cannot be used.
pub fn rebuild(
    source: &GrayImage,
    params: &PreprocessParams,
    source_to_working: &Homography,
    (width, height): (u32, u32),
) -> Option<GrayImage> {
    let limit = 4 * u64::from(source.width().max(source.height()));
    if width == 0 || height == 0 || u64::from(width.max(height)) > limit {
        return None;
    }
    let inverse = source_to_working.inverse()?;
    let mut blanked = None;
    let mut fill = 255;
    if params.correct_photo && params.perspective.is_none() {
        blanked = photo::remove_surroundings(source);
        fill = typical_level(blanked.as_ref().unwrap_or(source));
    }
    let gray = warp_onto(blanked.as_ref().unwrap_or(source), &inverse, width, height, fill);
    Some(enhance(gray, params))
}

/// Fill regions drawn with 45° hatching, so that hatched walls read as solid
/// ones. Returns the mask and the number of regions filled.
fn fill_hatching(ink: &Mask) -> (Mask, usize) {
    let (w, h) = (ink.width, ink.height);
    let mut fill = Mask::new(w, h);
    let mut regions = 0;
    // The two slants are independent, so each gets a thread.
    let slants = std::thread::scope(|scope| {
        let down = scope.spawn(|| hatched_areas(ink, true));
        (hatched_areas(ink, false), down.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    });
    for region in slants.0.into_iter().chain(slants.1) {
        regions += 1;
        for (x, y) in region {
            fill.set(x as usize, y as usize, true);
        }
    }
    if regions == 0 {
        return (ink.clone(), 0);
    }
    // Strokes stop short of the faces they meet, which leaves small notches
    // between the filled region and its outline; close those too.
    let both = ink.or(&fill);
    let notches = near(&fill, &both, |m| m.close(2.0));
    let around = near(&fill, &fill, |m| m.dilate(3.0));
    let mut out = ink.or(&fill);
    out.data.iter_mut().zip(notches.data.iter().zip(&around.data)).for_each(|(o, (&n, &a))| *o |= n && a);
    (out, regions)
}

/// Pixels of each region covered with strokes of one slant.
fn hatched_areas(ink: &Mask, down: bool) -> Vec<Vec<(u32, u32)>> {
    /// Shortest run along a diagonal that counts as part of a hatch stroke.
    /// Lines running other ways cross a diagonal in far fewer pixels.
    const RUN: usize = 5;
    /// Smallest region, in pixels, taken to be hatched.
    const AREA: usize = 600;
    let (w, h) = (ink.width, ink.height);
    let mut strokes = Mask::new(w, h);
    // Walk every diagonal once and keep its long runs.
    for k in 0..(w + h).saturating_sub(1) {
        let mut run = Vec::new();
        let first = k.saturating_sub(h - 1);
        for x in first..=k.min(w - 1) {
            let step = k - x;
            let y = if down { h - 1 - step } else { step };
            if ink.data[y * w + x] {
                run.push(y * w + x);
                continue;
            }
            if run.len() >= RUN {
                run.iter().for_each(|&i| strokes.data[i] = true);
            }
            run.clear();
        }
        if run.len() >= RUN {
            run.iter().for_each(|&i| strokes.data[i] = true);
        }
    }
    // Bridge the paper between neighbouring strokes; lone strokes (ticks,
    // parts of arcs) stay thin and are dropped by the opening.
    near(&strokes, &strokes, |m| m.close(3.5).open(2.0))
        .components()
        .into_iter()
        .filter(|region| {
            let inked = region.pixels.iter().filter(|&&(x, y)| ink.data[y as usize * w + x as usize]).count();
            // Solid fills are nearly all ink; hatching is mostly paper.
            let share = inked as f64 / region.pixels.len() as f64;
            region.pixels.len() >= AREA && (0.15..0.75).contains(&share)
        })
        .map(|region| region.pixels)
        .collect()
}

/// Apply a morphological operation to `source` only in the tiles near a pixel
/// of `active`; elsewhere the result is empty. The operation must not reach
/// further than the padding, so that each tile equals the whole-image result.
/// The tiles are shared between the processor's cores.
fn near(active: &Mask, source: &Mask, operation: impl Fn(&Mask) -> Mask + Sync) -> Mask {
    const TILE: usize = 128;
    const PAD: usize = 16;
    let (w, h) = (source.width, source.height);
    let window = |mask: &Mask, left: usize, top: usize| {
        let (x0, y0) = (left.saturating_sub(PAD), top.saturating_sub(PAD));
        let (x1, y1) = ((left + TILE + PAD).min(w), (top + TILE + PAD).min(h));
        let mut out = Mask::new(x1 - x0, y1 - y0);
        for y in y0..y1 {
            let row = (y - y0) * out.width;
            out.data[row..row + (x1 - x0)].copy_from_slice(&mask.data[y * w + x0..y * w + x1]);
        }
        out
    };
    let tiles: Vec<(usize, usize)> =
        (0..h).step_by(TILE).flat_map(|top| (0..w).step_by(TILE).map(move |left| (left, top))).collect();
    let next = AtomicUsize::new(0);
    let worker = || {
        std::iter::from_fn(|| tiles.get(next.fetch_add(1, Ordering::Relaxed)))
            .filter(|&&(left, top)| window(active, left, top).data.contains(&true))
            .map(|&(left, top)| (left, top, operation(&window(source, left, top))))
            .collect::<Vec<_>>()
    };
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let done = std::thread::scope(|scope| {
        let extra: Vec<_> = (1..cores.min(tiles.len())).map(|_| scope.spawn(worker)).collect();
        let mut done = worker();
        for thread in extra {
            done.extend(thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
        done
    });
    let mut out = Mask::new(w, h);
    for (left, top, tile) in done {
        let width = TILE.min(w - left);
        for y in top..(top + TILE).min(h) {
            let row = (y - top.saturating_sub(PAD)) * tile.width + (left - left.saturating_sub(PAD));
            out.data[y * w + left..y * w + left + width].copy_from_slice(&tile.data[row..row + width]);
        }
    }
    out
}

fn quarter_turn(src: &GrayImage, turns: u8) -> (GrayImage, Homography) {
    let (w, h) = (f64::from(src.width()), f64::from(src.height()));
    match turns % 4 {
        1 => (image::imageops::rotate90(src), Homography([[0.0, -1.0, h], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]])),
        2 => (image::imageops::rotate180(src), Homography([[-1.0, 0.0, w], [0.0, -1.0, h], [0.0, 0.0, 1.0]])),
        3 => (image::imageops::rotate270(src), Homography([[0.0, 1.0, 0.0], [-1.0, 0.0, w], [0.0, 0.0, 1.0]])),
        _ => (src.clone(), Homography::IDENTITY),
    }
}

/// Rotate clockwise about the image centre, expanding the canvas.
fn rotate(src: &GrayImage, degrees: f64, fill: u8) -> (GrayImage, Homography) {
    let (w, h) = (f64::from(src.width()), f64::from(src.height()));
    let r = Homography::translation(-w / 2.0, -h / 2.0).then(&Homography::rotation(degrees.to_radians()));
    let corners = [Point::new(0.0, 0.0), Point::new(w, 0.0), Point::new(w, h), Point::new(0.0, h)];
    let b = BBox::from_points(corners.map(|p| r.apply(p)));
    let (nw, nh) = ((b.width() - 1e-6).ceil() as u32, (b.height() - 1e-6).ceil() as u32);
    let forward = r.then(&Homography::translation(f64::from(nw) / 2.0, f64::from(nh) / 2.0));
    let inverse = forward.inverse().expect("rotation is invertible");
    (warp_onto(src, &inverse, nw, nh, fill), forward)
}

fn correct_perspective(src: &GrayImage, quad: [Point; 4]) -> Option<(GrayImage, Homography)> {
    let [tl, tr, br, bl] = quad;
    let width = tl.distance(tr).max(bl.distance(br)).round();
    let height = tl.distance(bl).max(tr.distance(br)).round();
    if !(width >= 16.0 && height >= 16.0 && width <= 16_384.0 && height <= 16_384.0) {
        return None;
    }
    let dst = [Point::new(0.0, 0.0), Point::new(width, 0.0), Point::new(width, height), Point::new(0.0, height)];
    let forward = Homography::from_quad(quad, dst)?;
    let inverse = forward.inverse()?;
    Some((warp(src, &inverse, width as u32, height as u32), forward))
}

/// Skew of the dominant horizontal/vertical structure, degrees clockwise.
/// Returns 0 when there is no clear structure.
pub fn estimate_skew(gray: &GrayImage) -> f64 {
    let level = otsu_level(gray);
    let longest = gray.width().max(gray.height()) as usize;
    let step = longest.div_ceil(1600).max(1);
    // Dark pixels on a boundary carry the orientation information.
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    let raw = gray.as_raw();
    let dark = |x: usize, y: usize| raw[y * w + x] <= level;
    let mut points = Vec::new();
    for y in (1..h.saturating_sub(1)).step_by(step) {
        for x in (1..w.saturating_sub(1)).step_by(step) {
            if dark(x, y) && !(dark(x - 1, y) && dark(x + 1, y) && dark(x, y - 1) && dark(x, y + 1)) {
                points.push((x as f64 / step as f64, y as f64 / step as f64));
            }
        }
    }
    if points.len() < 100 {
        return 0.0;
    }
    if points.len() > 60_000 {
        let k = points.len() / 60_000 + 1;
        points = points.into_iter().step_by(k).collect();
    }
    let bins = (longest / step) * 2 + 4;
    let score = |deg: f64| -> f64 {
        let (s, c) = deg.to_radians().sin_cos();
        let mut rows = vec![0u32; bins];
        let mut cols = vec![0u32; bins];
        let offset = bins as f64 / 2.0;
        for &(x, y) in &points {
            // Coordinates after removing a clockwise skew of `deg`.
            let u = x * c + y * s;
            let v = -x * s + y * c;
            cols[((u + offset * 0.5) as usize).min(bins - 1)] += 1;
            rows[((v + offset) as usize).min(bins - 1)] += 1;
        }
        rows.iter().chain(cols.iter()).map(|&n| f64::from(n) * f64::from(n)).sum()
    };
    let mut best = (0.0, score(0.0));
    let zero = best.1;
    let mut a = -MAX_DESKEW_DEG;
    while a <= MAX_DESKEW_DEG {
        let s = score(a);
        if s > best.1 {
            best = (a, s);
        }
        a += 0.5;
    }
    let coarse = best.0;
    for i in -10..=10 {
        let a = coarse + f64::from(i) * 0.05;
        let s = score(a);
        if s > best.1 {
            best = (a, s);
        }
    }
    // Require a real peak; scattered or curved drawings are left alone.
    if best.1 < zero * 1.03 && best.0.abs() > 1.0 { 0.0 } else { best.0 }
}

/// Divide by a coarse estimate of the paper brightness to remove shadows.
fn normalize_background(gray: &GrayImage) -> GrayImage {
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    let cell = (w.max(h) / 48).clamp(16, 128);
    let (gw, gh) = (w.div_ceil(cell), h.div_ceil(cell));
    let raw = gray.as_raw();
    // 90th percentile per cell is a robust paper estimate under dense linework.
    let mut grid = vec![255.0f32; gw * gh];
    for gy in 0..gh {
        for gx in 0..gw {
            let mut hist = [0u32; 256];
            let mut n = 0u32;
            for y in gy * cell..((gy + 1) * cell).min(h) {
                for x in gx * cell..((gx + 1) * cell).min(w) {
                    hist[raw[y * w + x] as usize] += 1;
                    n += 1;
                }
            }
            let mut acc = 0;
            for (v, &c) in hist.iter().enumerate() {
                acc += c;
                if acc * 10 >= n * 9 {
                    grid[gy * gw + gx] = v as f32;
                    break;
                }
            }
        }
    }
    // Cells inside large solid fills have no paper: take the brightest neighbour.
    let mut sorted = grid.clone();
    sorted.sort_by(f32::total_cmp);
    let paper = sorted[sorted.len() / 2];
    let source = grid.clone();
    for gy in 0..gh {
        for gx in 0..gw {
            if source[gy * gw + gx] < paper * 0.6 {
                let mut best = paper * 0.6;
                for ny in gy.saturating_sub(2)..(gy + 3).min(gh) {
                    for nx in gx.saturating_sub(2)..(gx + 3).min(gw) {
                        best = best.max(source[ny * gw + nx]);
                    }
                }
                grid[gy * gw + gx] = best;
            }
        }
    }
    let at = |gx: isize, gy: isize| {
        grid[gy.clamp(0, gh as isize - 1) as usize * gw + gx.clamp(0, gw as isize - 1) as usize]
    };
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        let fy = (y as f32 + 0.5) / cell as f32 - 0.5;
        let (y0, ty) = (fy.floor() as isize, fy - fy.floor());
        for x in 0..w {
            let fx = (x as f32 + 0.5) / cell as f32 - 0.5;
            let (x0, tx) = (fx.floor() as isize, fx - fx.floor());
            let bg = (at(x0, y0) * (1.0 - tx) + at(x0 + 1, y0) * tx) * (1.0 - ty)
                + (at(x0, y0 + 1) * (1.0 - tx) + at(x0 + 1, y0 + 1) * tx) * ty;
            out[y * w + x] = (f32::from(raw[y * w + x]) * 255.0 / bg.max(1.0)).min(255.0) as u8;
        }
    }
    GrayImage::from_raw(w as u32, h as u32, out).expect("buffer sized to image")
}

fn stretch_contrast(gray: &mut GrayImage) {
    let mut hist = [0u64; 256];
    for p in gray.pixels() {
        hist[p.0[0] as usize] += 1;
    }
    let total: u64 = hist.iter().sum();
    let percentile = |q: u64| {
        let mut acc = 0;
        for (v, &c) in hist.iter().enumerate() {
            acc += c;
            if acc * 1000 >= total * q {
                return v as i32;
            }
        }
        255
    };
    let (lo, hi) = (percentile(10), percentile(990));
    if hi - lo < 8 {
        return;
    }
    for p in gray.pixels_mut() {
        p.0[0] = ((i32::from(p.0[0]) - lo) * 255 / (hi - lo)).clamp(0, 255) as u8;
    }
}

fn median3(gray: &GrayImage) -> GrayImage {
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    let raw = gray.as_raw();
    let mut out = raw.clone();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let mut v = [0u8; 9];
            for j in 0..3 {
                v[j * 3..j * 3 + 3].copy_from_slice(&raw[(y + j - 1) * w + x - 1..(y + j - 1) * w + x + 2]);
            }
            v.sort_unstable();
            out[y * w + x] = v[4];
        }
    }
    GrayImage::from_raw(w as u32, h as u32, out).expect("buffer sized to image")
}

pub(crate) fn otsu_level(gray: &GrayImage) -> u8 {
    let mut hist = [0u64; 256];
    for p in gray.pixels() {
        hist[p.0[0] as usize] += 1;
    }
    let total: u64 = hist.iter().sum();
    let sum: f64 = hist.iter().enumerate().map(|(v, &c)| v as f64 * c as f64).sum();
    let (mut wb, mut sb, mut best, mut level) = (0u64, 0.0, -1.0, 127u8);
    for v in 0..256 {
        wb += hist[v];
        if wb == 0 {
            continue;
        }
        if wb == total {
            break;
        }
        sb += v as f64 * hist[v] as f64;
        let mb = sb / wb as f64;
        let mf = (sum - sb) / (total - wb) as f64;
        let between = wb as f64 * (total - wb) as f64 * (mb - mf) * (mb - mf);
        if between > best {
            best = between;
            level = v as u8;
        }
    }
    level
}

fn binarize(gray: &GrayImage, method: Threshold) -> Mask {
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    let global = |level: u8| Mask { width: w, height: h, data: gray.as_raw().iter().map(|&v| v <= level).collect() };
    match method {
        Threshold::Fixed { level } => global(level),
        // Otsu splits large solid fills from everything else and can leave
        // anti-aliased thin lines on the paper side. Those are added back with
        // a level close to the paper, but not around solid masses, where it
        // would only thicken them.
        Threshold::Auto => {
            let level = otsu_level(gray).clamp(96, 210);
            let faint = ink_floor(gray).min(210);
            let mut ink = global(level);
            if faint > level {
                let mass = near(&ink, &ink, |m| m.open(2.0).dilate(1.5));
                ink = ink.or(&global(faint).and_not(&mass));
            }
            ink
        }
        Threshold::Otsu => global(otsu_level(gray)),
        Threshold::Sauvola { window, k } => sauvola(gray, window.clamp(3, 501) as usize, k),
    }
}

/// The median grey of the page, which is its paper.
fn typical_level(gray: &GrayImage) -> u8 {
    let mut histogram = [0usize; 256];
    for &v in gray.as_raw() {
        histogram[usize::from(v)] += 1;
    }
    let mut seen = 0;
    let median = histogram.iter().position(|&n| {
        seen += n;
        2 * seen >= gray.as_raw().len()
    });
    median.unwrap_or(255) as u8
}

/// The level under which a faint stroke still counts as ink: about 31% below
/// the paper, which is taken to be the median of the page.
fn ink_floor(gray: &GrayImage) -> u8 {
    (u32::from(typical_level(gray)) * 69 / 100) as u8
}

fn sauvola(gray: &GrayImage, window: usize, k: f64) -> Mask {
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    let raw = gray.as_raw();
    let stride = w + 1;
    let mut sum = vec![0u64; stride * (h + 1)];
    let mut sq = vec![0u64; stride * (h + 1)];
    for y in 0..h {
        let (mut rs, mut rq) = (0u64, 0u64);
        for x in 0..w {
            let v = u64::from(raw[y * w + x]);
            rs += v;
            rq += v * v;
            sum[(y + 1) * stride + x + 1] = sum[y * stride + x + 1] + rs;
            sq[(y + 1) * stride + x + 1] = sq[y * stride + x + 1] + rq;
        }
    }
    let half = window / 2;
    let mut mask = Mask::new(w, h);
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(half), (y + half + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(half), (x + half + 1).min(w));
            let area = ((x1 - x0) * (y1 - y0)) as f64;
            let rect = |t: &[u64]| {
                (t[y1 * stride + x1] + t[y0 * stride + x0] - t[y0 * stride + x1] - t[y1 * stride + x0]) as f64
            };
            let mean = rect(&sum) / area;
            let std = (rect(&sq) / area - mean * mean).max(0.0).sqrt();
            let t = mean * (1.0 + k * (std / 128.0 - 1.0));
            mask.data[y * w + x] = f64::from(raw[y * w + x]) <= t;
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    fn drawing() -> GrayImage {
        let mut img = GrayImage::from_pixel(600, 400, Luma([250]));
        for y in 0..400 {
            for x in 0..600 {
                let frame = (80..520).contains(&x)
                    && (60..340).contains(&y)
                    && !((92..508).contains(&x) && (72..328).contains(&y));
                if frame || (200..206).contains(&x) && (72..328).contains(&y) {
                    img.put_pixel(x, y, Luma([20]));
                }
            }
        }
        img
    }

    #[test]
    fn deskew_recovers_known_rotation() {
        for angle in [-7.3, -1.2, 0.6, 4.0, 11.5] {
            let (rotated, _) = rotate(&drawing(), angle, 255);
            let found = estimate_skew(&rotated);
            assert!((found - angle).abs() <= 0.15, "angle {angle} found {found}");
        }
    }

    #[test]
    fn transforms_track_source_points() {
        let params = PreprocessParams {
            quarter_turns: 1,
            rotation_deg: 5.0,
            auto_deskew: false,
            normalize_background: false,
            crop: Some(document_model::CropRect { x: 10, y: 20, width: 300, height: 500 }),
            ..Default::default()
        };
        let mut src = GrayImage::from_pixel(600, 400, Luma([255]));
        for y in 195..205 {
            for x in 295..305 {
                src.put_pixel(x, y, Luma([0]));
            }
        }
        let out = preprocess(&src, &params);
        let p = out.source_to_working.apply(Point::new(300.0, 200.0));
        assert!(out.ink.get(p.x as isize, p.y as isize), "mapped point {p:?} should be ink");
    }

    #[test]
    fn the_working_image_is_rebuilt_from_the_recorded_transform() {
        // A sheet on a dark table, turned a little.
        let sheet = drawing();
        let turned = Homography::translation(-300.0, -200.0)
            .then(&Homography::rotation(3f64.to_radians()))
            .then(&Homography::translation(400.0, 300.0));
        let photo = warp_onto(&sheet, &turned.inverse().expect("rotation is invertible"), 800, 600, 60);
        for params in [PreprocessParams::default(), PreprocessParams { correct_photo: false, ..Default::default() }] {
            let out = preprocess(&photo, &params);
            let again = rebuild(&photo, &params, &out.source_to_working, out.gray.dimensions()).expect("rebuilt");
            assert_eq!(again.dimensions(), out.gray.dimensions());
            let differing =
                again.pixels().zip(out.gray.pixels()).filter(|(a, b)| a.0[0].abs_diff(b.0[0]) > 8).count();
            assert!(differing * 1000 <= again.as_raw().len(), "{differing} pixels differ");
        }
    }

    #[test]
    fn a_record_without_the_photo_setting_was_made_without_it() {
        let stored: PreprocessParams = serde_json::from_str(r#"{"auto_deskew":false}"#).expect("parse");
        assert!(!stored.correct_photo && PreprocessParams::default().correct_photo);
    }

    #[test]
    fn shadowed_page_still_binarizes() {
        let mut img = drawing();
        for (x, _, p) in img.enumerate_pixels_mut() {
            let shade = 1.0 - 0.55 * f64::from(x) / 600.0;
            p.0[0] = (f64::from(p.0[0]) * shade) as u8;
        }
        let out = preprocess(&img, &PreprocessParams { auto_deskew: false, ..Default::default() });
        assert!(out.ink.get(85, 200) && out.ink.get(515, 200));
        assert!(!out.ink.get(560, 200) && !out.ink.get(300, 200));
    }

    #[test]
    fn soft_thin_lines_survive_beside_solid_walls() {
        let mut img = GrayImage::from_pixel(300, 200, Luma([245]));
        for y in 20..60 {
            for x in 20..280 {
                img.put_pixel(x, y, Luma([10]));
            }
        }
        // An anti-aliased one pixel line, as on a photograph.
        for x in 20..280 {
            img.put_pixel(x, 120, Luma([150]));
        }
        let out = preprocess(&img, &PreprocessParams { auto_deskew: false, ..PreprocessParams::default() });
        assert!(out.ink.get(150, 120));
        assert!(!out.ink.get(150, 90));
    }

    #[test]
    fn working_by_tiles_gives_the_whole_image_result() {
        let mut m = Mask::new(700, 500);
        let mut state = 12345u32;
        let mut random = |limit: usize| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 8) as usize % limit
        };
        // Bars, blocks and hairlines of many sizes, with empty paper between.
        for _ in 0..160 {
            let (x0, y0) = (random(700), random(500));
            let longest = if random(4) == 0 { 200 } else { 12 };
            let (w, h) = (1 + random(longest), 1 + random(12));
            for y in y0..(y0 + h).min(500) {
                for x in x0..(x0 + w).min(700) {
                    m.set(x, y, true);
                }
            }
        }
        for operation in [
            |m: &Mask| m.close(3.5).open(2.0),
            |m: &Mask| m.open(2.0).dilate(1.5),
            |m: &Mask| m.close(2.0),
            |m: &Mask| m.dilate(3.0),
        ] {
            assert_eq!(near(&m, &m, operation).data, operation(&m).data);
        }
    }

    #[test]
    fn hatched_walls_are_filled_and_other_lines_are_left() {
        let mut img = GrayImage::from_pixel(400, 300, Luma([255]));
        let mut ink = |x: u32, y: u32| img.put_pixel(x, y, Luma([0]));
        // A hatched band 20 px thick between two outline faces.
        for x in 40..360 {
            for y in 50..70 {
                if y == 50 || y == 69 || (x + y) % 7 == 0 {
                    ink(x, y);
                }
            }
        }
        // Three close parallel lines, as a window is drawn.
        for x in 40..360 {
            [200, 206, 212].iter().for_each(|&y| ink(x, y));
        }
        let out = preprocess(&img, &PreprocessParams { auto_deskew: false, ..PreprocessParams::default() });
        assert!(out.ink.get(200, 60) && out.ink.get(203, 60));
        assert!(!out.ink.get(200, 203) && !out.ink.get(200, 209));
    }
}
