//! Classical vectorization: binary image → geometric evidence.
//!
//! All coordinates here are continuous working-image pixels (y down); pixel
//! `(i, j)` covers `[i, i+1] × [j, j+1]`.

mod contour;
mod raster;
mod runs;
mod skeleton;
mod stroke;
mod vector;

pub use contour::trace_contours;
pub use raster::{VectorizeOptions, vectorize_raster};
pub use runs::{Primitive, segment_path};
pub use skeleton::{skeletonize, trace_paths};
pub use stroke::{StrokeStats, stroke_stats};
pub use vector::from_vectors;

use geometry_engine::{Arc, Point, Segment};
use image_processing::Mask;

/// One face of a solid stroke. The solid side is `segment.direction().perp()`.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub segment: Segment,
}

impl Face {
    pub fn inward(&self) -> Point {
        self.segment.direction().perp()
    }
}

/// A curved face of a solid stroke.
#[derive(Clone, Copy, Debug)]
pub struct ArcFace {
    pub arc: Arc,
    /// True when the solid material lies farther from the centre than the arc.
    pub solid_outward: bool,
}

/// A thin line with its stroke width.
#[derive(Clone, Copy, Debug)]
pub struct ThinLine {
    pub segment: Segment,
    pub width: f64,
}

/// A compact solid region that is not part of a wall run.
#[derive(Clone, Debug)]
pub struct Blob {
    pub outline: Vec<Point>,
}

/// Everything the recognition stage needs, from either a raster or vector source.
pub struct Evidence {
    pub width: usize,
    pub height: usize,
    /// All ink, used for support checks.
    pub ink: Mask,
    /// Thick (solid) regions only.
    pub solid: Mask,
    pub faces: Vec<Face>,
    pub arc_faces: Vec<ArcFace>,
    pub lines: Vec<ThinLine>,
    pub arcs: Vec<Arc>,
    pub blobs: Vec<Blob>,
    /// Bounding boxes `(min, max)` of glyph-like marks.
    pub glyphs: Vec<(Point, Point)>,
    pub stroke: StrokeStats,
}
