use image_processing::Mask;

#[derive(Clone, Copy, Debug)]
pub struct StrokeStats {
    /// Dominant width of the drawing's linework, pixels.
    pub thin: f64,
    /// Strokes at least this wide are treated as solid material.
    pub solid_min: f64,
}

/// Length-weighted histogram of stroke widths measured on the distance ridge.
pub fn stroke_stats(ink: &Mask) -> StrokeStats {
    let d = ink.distance_sq_to(false);
    let (w, h) = (ink.width, ink.height);
    let mut hist = [0u64; 128];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            if !ink.data[i] {
                continue;
            }
            let v = d[i];
            // Ridge across the stroke: a maximum in at least one axis.
            let horizontal = v >= d[i - 1] && v >= d[i + 1] && (v > d[i - 1] || v > d[i + 1] || v <= 1.0);
            let vertical = v >= d[i - w] && v >= d[i + w] && (v > d[i - w] || v > d[i + w] || v <= 1.0);
            if horizontal || vertical {
                let width = (2.0 * v.sqrt() - 1.0).round().clamp(1.0, 127.0) as usize;
                hist[width] += 1;
            }
        }
    }
    let thin = (1..12).max_by_key(|&i| (hist[i], std::cmp::Reverse(i))).unwrap_or(2) as f64;
    let thin = if hist.iter().all(|&c| c == 0) { 2.0 } else { thin };
    StrokeStats { thin, solid_min: (1.6 * thin + 2.0).clamp(5.0, 16.0) }
}
