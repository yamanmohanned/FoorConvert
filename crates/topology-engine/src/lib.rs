//! Wall connectivity: collinear merging, junction reconstruction and room
//! polygonisation. Everything works in plan units.

mod bodies;
mod junction;
mod merge;
mod rooms;

pub use bodies::{wall_bodies, wall_outline};
pub use junction::{JunctionReport, snap_junctions};
pub use merge::{collinear_gap, merge_collinear_walls, merged_segment};
pub use rooms::{Room, find_rooms, planar_faces};

use document_model::WallAxis;

/// A wall while it is being reconstructed.
#[derive(Clone, Copy, Debug)]
pub struct WallDraft {
    pub axis: WallAxis,
    pub thickness: f64,
    pub confidence: f64,
}
