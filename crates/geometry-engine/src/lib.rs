//! Double precision 2D geometry used by every FloorConvert subsystem.
//!
//! Coordinates are "plan units" (working-image pixels, y up) unless a function
//! says otherwise. See `docs/GEOMETRY_SPECIFICATION.md`.

mod arc;
pub mod boolean;
mod fit;
mod point;
mod polygon;
mod segment;
mod tolerance;
mod transform;

pub use arc::{Arc, normalize_angle};
pub use fit::{FittedCircle, FittedLine, fit_circle, fit_line, simplify_rdp};
pub use point::Point;
pub use polygon::{BBox, Polygon, point_in_ring, ring_area, ring_centroid, ring_is_simple};
pub use segment::{LineIntersection, Segment};
pub use tolerance::Tolerances;
pub use transform::Homography;
