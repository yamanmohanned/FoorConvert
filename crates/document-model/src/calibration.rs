use geometry_engine::Point;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    #[default]
    Mm,
    Cm,
    M,
    In,
    Ft,
}

impl Unit {
    pub fn millimetres(self) -> f64 {
        match self {
            Unit::Mm => 1.0,
            Unit::Cm => 10.0,
            Unit::M => 1000.0,
            Unit::In => 25.4,
            Unit::Ft => 304.8,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Unit::Mm => "mm",
            Unit::Cm => "cm",
            Unit::M => "m",
            Unit::In => "in",
            Unit::Ft => "ft",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceKind {
    /// Distance entered by the user between two picked points.
    #[default]
    Distance,
    /// Stated drawing scale of a PDF page (for example 1:100).
    DrawingScale,
    /// A recognised dimension text the user confirmed.
    ConfirmedDimension,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reference {
    pub p1: Point,
    pub p2: Point,
    pub distance_mm: f64,
    #[serde(default)]
    pub kind: ReferenceKind,
}

impl Reference {
    pub fn length_units(&self) -> f64 {
        self.p1.distance(self.p2)
    }

    pub fn is_valid(&self) -> bool {
        self.distance_mm.is_finite() && self.distance_mm > 0.0 && self.length_units() > 1e-6
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalibrationStatus {
    Uncalibrated,
    SingleReference,
    Consistent,
    Inconsistent,
}

/// Maximum relative residual for multiple references to count as consistent.
const CONSISTENCY_LIMIT: f64 = 0.01;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    pub references: Vec<Reference>,
}

impl Calibration {
    /// Least-squares millimetres per plan unit, `None` when uncalibrated.
    pub fn mm_per_unit(&self) -> Option<f64> {
        let (num, den) = self.references.iter().filter(|r| r.is_valid()).fold((0.0, 0.0), |(n, d), r| {
            let l = r.length_units();
            (n + l * r.distance_mm, d + l * l)
        });
        (den > 0.0).then_some(num / den)
    }

    /// `k·L − d` in millimetres for every valid reference.
    pub fn residuals_mm(&self) -> Vec<f64> {
        let Some(k) = self.mm_per_unit() else { return Vec::new() };
        self.references.iter().filter(|r| r.is_valid()).map(|r| k * r.length_units() - r.distance_mm).collect()
    }

    pub fn max_relative_residual(&self) -> Option<f64> {
        let res = self.residuals_mm();
        (res.len() >= 2).then(|| {
            res.iter()
                .zip(self.references.iter().filter(|r| r.is_valid()))
                .map(|(e, r)| (e / r.distance_mm).abs())
                .fold(0.0, f64::max)
        })
    }

    pub fn status(&self) -> CalibrationStatus {
        match (self.references.iter().filter(|r| r.is_valid()).count(), self.max_relative_residual()) {
            (0, _) => CalibrationStatus::Uncalibrated,
            (1, _) => CalibrationStatus::SingleReference,
            (_, Some(r)) if r <= CONSISTENCY_LIMIT => CalibrationStatus::Consistent,
            _ => CalibrationStatus::Inconsistent,
        }
    }
}
