use serde::{Deserialize, Serialize};

/// Tolerances in plan units, derived from the drawing's wall thickness.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tolerances {
    pub point_eps: f64,
    pub snap: f64,
    /// Radians.
    pub angle_parallel: f64,
    pub collinear_offset: f64,
}

impl Tolerances {
    pub fn for_thickness(t: f64) -> Self {
        Self {
            point_eps: 1e-6,
            snap: (0.25 * t).max(2.0),
            angle_parallel: 3.0_f64.to_radians(),
            collinear_offset: (0.35 * t).max(2.0),
        }
    }

    /// How far a wall end may be extended to meet a junction.
    pub fn junction_reach(&self, t1: f64, t2: f64) -> f64 {
        1.35 * t1.max(t2) + self.snap
    }
}

impl Default for Tolerances {
    fn default() -> Self {
        Self::for_thickness(10.0)
    }
}
