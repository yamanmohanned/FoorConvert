use geometry_engine::Point;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case")]
#[derive(Default)]
pub enum Threshold {
    /// Otsu when the page is evenly lit, Sauvola otherwise.
    #[default]
    Auto,
    Otsu,
    /// Local adaptive threshold.
    Sauvola {
        window: u32,
        k: f64,
    },
    Fixed {
        level: u8,
    },
}

/// Non-destructive preprocessing recipe. Applying it never changes the source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreprocessParams {
    /// Quarter turns clockwise, applied first.
    pub quarter_turns: u8,
    /// Source-pixel corners (TL, TR, BR, BL) of a photographed sheet.
    pub perspective: Option<[Point; 4]>,
    /// Blank what surrounds a photographed sheet and undo the camera's angle.
    /// On for new conversions; a stored document that does not name it was
    /// made without it.
    #[serde(default)]
    pub correct_photo: bool,
    /// Extra rotation in degrees, positive is clockwise on screen.
    pub rotation_deg: f64,
    pub auto_deskew: bool,
    /// Region of interest, in pixels of the image after rotation.
    pub crop: Option<CropRect>,
    pub normalize_background: bool,
    /// Contrast stretch between the 1st and 99th percentile.
    pub enhance_contrast: bool,
    /// 3×3 median filter.
    pub denoise: bool,
    pub threshold: Threshold,
    /// Connected ink blobs with fewer pixels than this are removed.
    pub min_component_px: u32,
    /// Bridge breaks of up to this many pixels along lines (morphological close).
    pub close_gaps_px: u32,
    /// Ignore light ink (grid lines, watermarks) above this gray level.
    pub remove_light_background: Option<u8>,
    /// Read 45° hatched regions as solid.
    pub fill_hatching: bool,
}

impl Default for PreprocessParams {
    fn default() -> Self {
        Self {
            quarter_turns: 0,
            perspective: None,
            correct_photo: true,
            rotation_deg: 0.0,
            auto_deskew: true,
            crop: None,
            normalize_background: true,
            enhance_contrast: false,
            denoise: false,
            threshold: Threshold::Auto,
            min_component_px: 6,
            close_gaps_px: 0,
            remove_light_background: None,
            fill_hatching: true,
        }
    }
}
