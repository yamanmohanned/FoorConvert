//! Dimension texts read from a PDF text layer. They are suggestions only: the
//! drawing is calibrated when the user confirms one.

use document_model::geom::{Point, Segment};

/// Parse a dimension label into millimetres.
///
/// Explicit units are honoured. A bare integer of at least 100 is read as
/// millimetres and a bare decimal below 100 as metres, the usual architectural
/// conventions; anything else is not treated as a dimension.
pub fn parse_dimension(text: &str) -> Option<f64> {
    let t = text.trim().to_ascii_lowercase().replace(',', ".");
    if t.is_empty() || t.len() > 24 {
        return None;
    }
    if t.contains('\'') || t.ends_with('"') {
        return parse_imperial(&t);
    }
    let split = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    let (number, unit) = t.split_at(split);
    let value: f64 = number.parse().ok()?;
    if !(value.is_finite() && value > 0.0) {
        return None;
    }
    let mm = match unit.trim() {
        "mm" => value,
        "cm" => value * 10.0,
        "m" => value * 1000.0,
        "" if !number.contains('.') && value >= 100.0 => value,
        "" if number.contains('.') && value < 100.0 => value * 1000.0,
        _ => return None,
    };
    (50.0..=1_000_000.0).contains(&mm).then_some(mm)
}

fn parse_imperial(t: &str) -> Option<f64> {
    let (feet, rest) = match t.split_once('\'') {
        Some((f, r)) => (f.trim().parse::<f64>().ok()?, r),
        None => (0.0, t),
    };
    let inches = rest.trim().trim_start_matches('-').trim().trim_end_matches('"').trim();
    let inches = if inches.is_empty() {
        0.0
    } else {
        // "6", "6 1/2" or "1/2".
        inches.split_whitespace().try_fold(0.0, |acc, part| match part.split_once('/') {
            Some((n, d)) => {
                let d: f64 = d.parse().ok()?;
                (d > 0.0).then_some(acc + n.parse::<f64>().ok()? / d)
            }
            None => Some(acc + part.parse::<f64>().ok()?),
        })?
    };
    let mm = feet * 304.8 + inches * 25.4;
    (mm >= 50.0).then_some(mm)
}

/// The linework segment a label dimensions: parallel to the baseline, close to
/// it and spanning the label.
pub fn dimension_line(center: Point, baseline: Point, size: f64, width: f64, lines: &[Segment]) -> Option<usize> {
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            let t = l.project(center);
            l.length() > width * 1.2
                && l.direction().dot(baseline).abs() > 0.995
                && (0.2..=0.8).contains(&t)
                && l.line_distance(center) <= 1.8 * size
        })
        .min_by(|a, b| a.1.line_distance(center).total_cmp(&b.1.line_distance(center)))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_notations() {
        for (text, mm) in [
            ("9000", 9000.0),
            ("3.50", 3500.0),
            ("3,50 m", 3500.0),
            ("350cm", 3500.0),
            ("11'-6\"", 3505.2),
            ("12'", 3657.6),
            ("6 1/2\"", 165.1),
        ] {
            let got = parse_dimension(text).unwrap_or_else(|| panic!("{text}"));
            assert!((got - mm).abs() < 1e-9, "{text}: {got}");
        }
        for text in ["", "KITCHEN", "12", "A-101", "1:100", "3.5.1", "450000000"] {
            assert_eq!(parse_dimension(text), None, "{text}");
        }
    }
}
