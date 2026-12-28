use std::fmt::Write;

use document_model::{Document, EntityKind, ReviewState};
use serde_json::json;

use crate::drawing::ExportOptions;

/// The authoritative document with derived context for downstream tools.
pub fn write_json(doc: &Document, _options: &ExportOptions) -> String {
    let value = json!({
        "format": "floorconvert-geometry",
        "version": document_model::SCHEMA_VERSION,
        "coordinates": "plan units, y up; multiply by mm_per_unit for millimetres",
        "mm_per_unit": doc.calibration.mm_per_unit(),
        "calibration_status": doc.calibration.status(),
        "document": doc,
    });
    serde_json::to_string_pretty(&value).expect("documents always serialise")
}

fn field(s: &str) -> String {
    // Neutralise spreadsheet formula injection from recognised text.
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
    if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

/// One row per entity; dimensions are blank when the drawing is uncalibrated.
pub fn write_csv(doc: &Document) -> String {
    let k = doc.calibration.mm_per_unit();
    let mm = |v: f64| k.map_or(String::new(), |k| format!("{:.1}", v * k));
    let m2 = |v: f64| k.map_or(String::new(), |k| format!("{:.3}", v * k * k / 1e6));
    let mut out = String::from("id,type,layer,label,length_mm,width_mm,area_m2,confidence,review\r\n");
    for e in doc.entities.values().filter(|e| e.review != ReviewState::Rejected) {
        let (label, length, width, area) = match &e.kind {
            EntityKind::Wall { axis, thickness } => (String::new(), mm(axis.length()), mm(*thickness), String::new()),
            EntityKind::Room { outline, label } => (label.clone(), String::new(), String::new(), m2(outline.area())),
            EntityKind::Text { content, .. } => (content.clone(), String::new(), String::new(), String::new()),
            other => match other.hosted() {
                Some(s) => (String::new(), String::new(), mm(s.width()), String::new()),
                None => (String::new(), String::new(), String::new(), String::new()),
            },
        };
        let _ = write!(
            out,
            "{},{},{},{},{length},{width},{area},{},{}\r\n",
            e.id.0,
            e.kind.type_name(),
            field(&e.layer),
            field(&label),
            e.confidence.map_or(String::new(), |c| format!("{c:.2}")),
            format!("{:?}", e.review).to_lowercase(),
        );
    }
    out
}
