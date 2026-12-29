//! Binary images and the morphological primitives built on an exact
//! Euclidean distance transform.

use rayon::prelude::*;

/// Binary image; `true` means ink.
#[derive(Clone, PartialEq, Debug)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub data: Vec<bool>,
}

/// A connected set of ink pixels (8-connectivity).
#[derive(Clone, Debug)]
pub struct Component {
    pub pixels: Vec<(u32, u32)>,
    pub min_x: u32,
    pub min_y: u32,
    pub max_x: u32,
    pub max_y: u32,
}

impl Component {
    pub fn width(&self) -> u32 {
        self.max_x - self.min_x + 1
    }

    pub fn height(&self) -> u32 {
        self.max_y - self.min_y + 1
    }

    /// Ink pixels divided by bounding-box area.
    pub fn fill_ratio(&self) -> f64 {
        self.pixels.len() as f64 / (f64::from(self.width()) * f64::from(self.height()))
    }
}

impl Mask {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, data: vec![false; width * height] }
    }

    #[inline]
    pub fn get(&self, x: isize, y: isize) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < self.width
            && (y as usize) < self.height
            && self.data[y as usize * self.width + x as usize]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, v: bool) {
        if x < self.width && y < self.height {
            self.data[y * self.width + x] = v;
        }
    }

    pub fn count(&self) -> usize {
        self.data.iter().filter(|&&v| v).count()
    }

    pub fn and_not(&self, other: &Mask) -> Mask {
        Mask {
            width: self.width,
            height: self.height,
            data: self.data.iter().zip(&other.data).map(|(&a, &b)| a && !b).collect(),
        }
    }

    pub fn or(&self, other: &Mask) -> Mask {
        Mask {
            width: self.width,
            height: self.height,
            data: self.data.iter().zip(&other.data).map(|(&a, &b)| a || b).collect(),
        }
    }

    /// Squared distance from every pixel to the nearest pixel equal to
    /// `target` (Felzenszwalb & Huttenlocher). Pixels outside the image count
    /// as background, so `target == false` treats the border as background.
    pub fn distance_sq_to(&self, target: bool) -> Vec<f32> {
        let (w, h) = (self.width, self.height);
        /// Larger than any squared distance in an image.
        const INF: f32 = 1e12;
        let pad = usize::from(!target);
        let (pw, ph) = (w + 2 * pad, h + 2 * pad);
        let mut grid = vec![0.0f32; pw * ph];
        if target {
            for (g, &v) in grid.iter_mut().zip(&self.data) {
                *g = if v { 0.0 } else { INF };
            }
        } else {
            for y in 0..h {
                for x in 0..w {
                    grid[(y + 1) * pw + x + 1] = if self.data[y * w + x] { INF } else { 0.0 };
                }
            }
        }
        // Columns (transposed for cache locality), then rows.
        let mut columns = vec![0.0f32; pw * ph];
        columns.par_chunks_mut(ph).enumerate().for_each(|(x, col)| {
            let f: Vec<f32> = (0..ph).map(|y| grid[y * pw + x]).collect();
            transform_1d(&f, col);
        });
        grid.par_chunks_mut(pw).enumerate().for_each(|(y, row)| {
            let f: Vec<f32> = (0..pw).map(|x| columns[x * ph + y]).collect();
            transform_1d(&f, row);
        });
        if pad == 0 {
            return grid;
        }
        let mut out = vec![0.0f32; w * h];
        for y in 0..h {
            out[y * w..(y + 1) * w].copy_from_slice(&grid[(y + 1) * pw + 1..(y + 1) * pw + 1 + w]);
        }
        out
    }

    /// Erosion by a disk of the given radius.
    pub fn erode(&self, radius: f32) -> Mask {
        let d = self.distance_sq_to(false);
        let r2 = radius * radius;
        Mask { width: self.width, height: self.height, data: d.iter().map(|&v| v > r2).collect() }
    }

    /// Dilation by a disk of the given radius.
    pub fn dilate(&self, radius: f32) -> Mask {
        let d = self.distance_sq_to(true);
        let r2 = radius * radius;
        Mask { width: self.width, height: self.height, data: d.iter().map(|&v| v <= r2).collect() }
    }

    /// Removes strokes thinner than about `2·radius`.
    pub fn open(&self, radius: f32) -> Mask {
        self.erode(radius).dilate(radius)
    }

    pub fn close(&self, radius: f32) -> Mask {
        self.dilate(radius).erode(radius)
    }

    /// Connected components with 8-connectivity, in scan order.
    pub fn components(&self) -> Vec<Component> {
        let mut seen = vec![false; self.data.len()];
        let mut out = Vec::new();
        let mut stack = Vec::new();
        for start in 0..self.data.len() {
            if !self.data[start] || seen[start] {
                continue;
            }
            seen[start] = true;
            stack.push(start);
            let mut c = Component { pixels: Vec::new(), min_x: u32::MAX, min_y: u32::MAX, max_x: 0, max_y: 0 };
            while let Some(i) = stack.pop() {
                let (x, y) = (i % self.width, i / self.width);
                c.pixels.push((x as u32, y as u32));
                c.min_x = c.min_x.min(x as u32);
                c.max_x = c.max_x.max(x as u32);
                c.min_y = c.min_y.min(y as u32);
                c.max_y = c.max_y.max(y as u32);
                for ny in y.saturating_sub(1)..=(y + 1).min(self.height - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(self.width - 1) {
                        let j = ny * self.width + nx;
                        if self.data[j] && !seen[j] {
                            seen[j] = true;
                            stack.push(j);
                        }
                    }
                }
            }
            out.push(c);
        }
        out
    }
}

/// Lower envelope of parabolas.
fn transform_1d(f: &[f32], out: &mut [f32]) {
    let n = f.len();
    let mut v = vec![0usize; n];
    // Intersections need f64: positions squared pass the integers that f32
    // holds exactly once an image is wider than 4096 pixels.
    let mut z = vec![0.0f64; n + 1];
    let mut k = 0usize;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    for q in 1..n {
        loop {
            let p = v[k];
            let s =
                ((f64::from(f[q]) + (q * q) as f64) - (f64::from(f[p]) + (p * p) as f64)) / (2.0 * (q - p) as f64);
            if s <= z[k] && k > 0 {
                k -= 1;
                continue;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f64::INFINITY;
            break;
        }
    }
    k = 0;
    for (q, o) in out.iter_mut().enumerate() {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let d = q as f32 - v[k] as f32;
        *o = d * d + f[v[k]];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_transform_matches_brute_force() {
        let mut m = Mask::new(23, 17);
        for (x, y) in [(3, 4), (10, 2), (20, 15), (21, 15), (0, 0)] {
            m.set(x, y, true);
        }
        let d = m.distance_sq_to(true);
        for y in 0..17isize {
            for x in 0..23isize {
                let brute = (0..17isize)
                    .flat_map(|j| (0..23isize).map(move |i| (i, j)))
                    .filter(|&(i, j)| m.get(i, j))
                    .map(|(i, j)| ((i - x).pow(2) + (j - y).pow(2)) as f32)
                    .fold(f32::INFINITY, f32::min);
                assert_eq!(d[y as usize * 23 + x as usize], brute, "at {x},{y}");
            }
        }
    }

    #[test]
    fn distances_stay_exact_far_from_the_origin() {
        // Single precision goes wrong past 4096 pixels.
        let mut m = Mask::new(12_000, 5);
        for x in (0..12_000).filter(|x| x % 7 == 0 || x % 11 == 3) {
            m.set(x, 2, true);
        }
        let d = m.distance_sq_to(true);
        for x in 0..12_000usize {
            let nearest = (x.saturating_sub(12)..(x + 13).min(12_000))
                .filter(|&i| m.get(i as isize, 2))
                .map(|i| i.abs_diff(x))
                .min()
                .expect("a mark nearby");
            assert_eq!(d[2 * 12_000 + x], (nearest * nearest) as f32, "at {x}");
        }
    }

    #[test]
    fn opening_removes_thin_lines_and_keeps_bars() {
        let mut m = Mask::new(60, 60);
        for x in 5..55 {
            m.set(x, 10, true);
            m.set(x, 11, true);
            for y in 30..42 {
                m.set(x, y, true);
            }
        }
        let o = m.open(2.5);
        assert!(!o.get(30, 10));
        assert!(o.get(30, 36));
        assert_eq!(m.components().len(), 2);
    }
}
