use std::fmt::Write;

use document_model::geom::{Arc, Point};

use crate::drawing::{Drawing, Shape};

/// Stroke colour per layer, legible on white.
pub(crate) fn layer_rgb(layer: &str) -> (u8, u8, u8) {
    match layer {
        "A-WALL" => (20, 22, 26),
        "A-WALL-CENTER" => (170, 175, 184),
        "A-DOOR" => (0, 122, 150),
        "A-WINDOW" => (30, 90, 200),
        "A-COLUMN" => (150, 100, 0),
        "A-STAIR" => (130, 50, 150),
        "A-ROOM" => (120, 160, 130),
        "A-DIMS" => (40, 130, 60),
        "A-TEXT" => (50, 55, 65),
        _ => (190, 70, 60),
    }
}

fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            c => c.to_string(),
        })
        .collect()
}

/// Points approximating a curve, fine enough for print.
pub(crate) fn arc_points(center: Point, radius: f64, start: f64, sweep: f64) -> Vec<Point> {
    Arc::new(center, radius, start, sweep).tessellate((radius * 0.001).max(1e-6))
}

pub fn write_svg(drawing: &Drawing) -> String {
    let b = drawing.bbox();
    let margin = (b.width().max(b.height()) * 0.02).max(1.0);
    let b = b.expanded(margin);
    let stroke = (b.width().max(b.height()) / 1800.0).max(1e-3);
    // SVG's y axis points down.
    let t = |p: Point| (p.x - b.min.x, b.max.y - p.y);
    let unit = match drawing.unit {
        Some(u) => u.symbol(),
        None => "px",
    };
    let physical = matches!(unit, "mm" | "cm" | "in");
    let size = if physical {
        format!(r#" width="{:.3}{unit}" height="{:.3}{unit}""#, b.width(), b.height())
    } else {
        String::new()
    };
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"{size} viewBox=\"0 0 {:.6} {:.6}\" fill=\"none\" stroke-width=\"{stroke:.6}\">\n",
        b.width(),
        b.height()
    );
    let mut layers: Vec<&str> = Vec::new();
    for item in &drawing.shapes {
        if !layers.contains(&item.layer.as_str()) {
            layers.push(&item.layer);
        }
    }
    let path = |points: &[Point], closed: bool| {
        let mut d = String::new();
        for (i, &p) in points.iter().enumerate() {
            let (x, y) = t(p);
            let _ = write!(d, "{}{x:.6} {y:.6}", if i == 0 { "M" } else { "L" });
        }
        if closed {
            d.push('Z');
        }
        d
    };
    let text = |out: &mut String,
                at: Point,
                height: f64,
                rotation: f64,
                content: &str,
                centered: bool,
                color: &str| {
        let (x, y) = t(at);
        let anchor = if centered { "middle" } else { "start" };
        let _ = writeln!(
            out,
            r#"<text x="{x:.6}" y="{y:.6}" font-family="sans-serif" font-size="{:.6}" text-anchor="{anchor}" fill="{color}" stroke="none" transform="rotate({:.4} {x:.6} {y:.6})">{}</text>"#,
            height / 0.72,
            -rotation.to_degrees(),
            escape(content)
        );
    };
    for layer in layers {
        let (r, g, bl) = layer_rgb(layer);
        let color = format!("#{r:02x}{g:02x}{bl:02x}");
        let _ = writeln!(out, r#"<g id="{}" stroke="{color}">"#, escape(layer));
        for item in drawing.shapes.iter().filter(|i| i.layer == layer) {
            match &item.shape {
                Shape::Line { a, b } => {
                    let _ = writeln!(out, r#"<path d="{}"/>"#, path(&[*a, *b], false));
                }
                Shape::Polyline { points, closed } => {
                    let _ = writeln!(out, r#"<path d="{}"/>"#, path(points, *closed));
                }
                Shape::Arc { center, radius, start, sweep } => {
                    let _ = writeln!(
                        out,
                        r#"<path d="{}"/>"#,
                        path(&arc_points(*center, *radius, *start, *sweep), false)
                    );
                }
                Shape::Circle { center, radius } => {
                    let (x, y) = t(*center);
                    let _ = writeln!(out, r#"<circle cx="{x:.6}" cy="{y:.6}" r="{radius:.6}"/>"#);
                }
                Shape::Text { anchor, height, rotation, content, centered } => {
                    text(&mut out, *anchor, *height, *rotation, content, *centered, &color)
                }
                Shape::Door { hinge, width, angle, mirrored, open_deg } => {
                    let open = open_deg.to_radians() * if *mirrored { -1.0 } else { 1.0 };
                    let tip = *hinge + Point::from_angle(angle + open) * *width;
                    let start = if *mirrored { angle + open } else { *angle };
                    let _ = writeln!(out, r#"<path d="{}"/>"#, path(&[*hinge, tip], false));
                    let _ = writeln!(
                        out,
                        r#"<path d="{}"/>"#,
                        path(&arc_points(*hinge, *width, start, open.abs()), false)
                    );
                }
                Shape::Dimension { p1, p2, offset, label, text_height } => {
                    let dir = (*p2 - *p1).normalized();
                    let n = dir.perp() * *offset;
                    let _ = writeln!(out, r#"<path d="{}"/>"#, path(&[*p1, *p1 + n, *p2 + n, *p2], false));
                    let mut angle = dir.angle();
                    if angle.abs() > std::f64::consts::FRAC_PI_2 + 1e-9 {
                        angle += std::f64::consts::PI;
                    }
                    let at = (*p1 + n).midpoint(*p2 + n) + Point::from_angle(angle).perp() * (text_height * 0.4);
                    text(&mut out, at, *text_height, angle, label, true, &color);
                }
            }
        }
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    out
}
