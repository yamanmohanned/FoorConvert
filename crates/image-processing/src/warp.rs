use geometry_engine::{Homography, Point};
use image::GrayImage;
use rayon::prelude::*;

/// Resample `src` so that output pixel `q` shows source point `inverse(q)`.
/// Pixels mapping outside the source are white.
pub fn warp(src: &GrayImage, inverse: &Homography, width: u32, height: u32) -> GrayImage {
    warp_onto(src, inverse, width, height, 255)
}

/// [`warp`] with the given grey outside the source.
pub(crate) fn warp_onto(src: &GrayImage, inverse: &Homography, width: u32, height: u32, fill: u8) -> GrayImage {
    let (sw, sh) = (src.width() as i64, src.height() as i64);
    let raw = src.as_raw();
    let sample = |x: i64, y: i64| -> f64 {
        if x < 0 || y < 0 || x >= sw || y >= sh { f64::from(fill) } else { f64::from(raw[(y * sw + x) as usize]) }
    };
    let mut data = vec![fill; width as usize * height as usize];
    data.par_chunks_mut(width as usize).enumerate().for_each(|(y, row)| {
        for (x, out) in row.iter_mut().enumerate() {
            let p = inverse.apply(Point::new(x as f64 + 0.5, y as f64 + 0.5));
            let (fx, fy) = (p.x - 0.5, p.y - 0.5);
            if !(fx > -1.0 && fy > -1.0 && fx < sw as f64 && fy < sh as f64) {
                continue;
            }
            let (x0, y0) = (fx.floor(), fy.floor());
            let (tx, ty) = (fx - x0, fy - y0);
            let (x0, y0) = (x0 as i64, y0 as i64);
            let top = sample(x0, y0) * (1.0 - tx) + sample(x0 + 1, y0) * tx;
            let bottom = sample(x0, y0 + 1) * (1.0 - tx) + sample(x0 + 1, y0 + 1) * tx;
            *out = (top * (1.0 - ty) + bottom * ty).round() as u8;
        }
    });
    GrayImage::from_raw(width, height, data).expect("buffer sized to image")
}
