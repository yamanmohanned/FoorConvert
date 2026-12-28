use document_model::geom::Point;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::vello_cpu::color::palette::css::WHITE;
use pdf_writer::{Content, Name, Pdf, Rect, Ref, Str};

use crate::ExportError;
use crate::drawing::{Drawing, Shape};
use crate::svg::{arc_points, layer_rgb};

/// Longest page side in points (A3 landscape).
const PAGE_LONG: f64 = 1190.0;
const MARGIN: f64 = 36.0;

/// Single page PDF fitted to the drawing. It is a presentation copy: use DXF
/// or JSON when true coordinates are needed.
pub fn write_pdf(drawing: &Drawing) -> Vec<u8> {
    let b = drawing.bbox();
    let (w, h) = (b.width().max(1e-9), b.height().max(1e-9));
    let scale = (PAGE_LONG - 2.0 * MARGIN) / w.max(h);
    let page = (w * scale + 2.0 * MARGIN, h * scale + 2.0 * MARGIN);
    let t = |p: Point| (((p.x - b.min.x) * scale + MARGIN) as f32, ((p.y - b.min.y) * scale + MARGIN) as f32);

    let mut c = Content::new();
    let polyline = |c: &mut Content, pts: &[Point], closed: bool| {
        for (i, &p) in pts.iter().enumerate() {
            let (x, y) = t(p);
            if i == 0 {
                c.move_to(x, y);
            } else {
                c.line_to(x, y);
            }
        }
        if closed {
            c.close_path();
        }
        c.stroke();
    };
    let text = |c: &mut Content, at: Point, height: f64, rotation: f64, content: &str, centered: bool| {
        // WinAnsi covers the Latin-1 range, including the superscript two.
        let bytes: Vec<u8> = content
            .chars()
            .map(|ch| if (ch as u32) < 256 && !ch.is_control() { ch as u32 as u8 } else { b'?' })
            .collect();
        let size = (height * scale / 0.72) as f32;
        let (sin, cos) = (rotation.sin() as f32, rotation.cos() as f32);
        let half = if centered { bytes.len() as f32 * size * 0.28 } else { 0.0 };
        let (x, y) = t(at);
        c.begin_text();
        c.set_font(Name(b"F1"), size);
        c.set_text_matrix([cos, sin, -sin, cos, x - cos * half, y - sin * half]);
        c.show(Str(&bytes));
        c.end_text();
    };
    for item in &drawing.shapes {
        let (r, g, bl) = layer_rgb(&item.layer);
        let rgb = (f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(bl) / 255.0);
        c.set_stroke_rgb(rgb.0, rgb.1, rgb.2);
        c.set_fill_rgb(rgb.0, rgb.1, rgb.2);
        c.set_line_width(if item.layer == "A-WALL" { 1.1 } else { 0.55 });
        match &item.shape {
            Shape::Line { a, b } => polyline(&mut c, &[*a, *b], false),
            Shape::Polyline { points, closed } => polyline(&mut c, points, *closed),
            Shape::Arc { center, radius, start, sweep } => {
                polyline(&mut c, &arc_points(*center, *radius, *start, *sweep), false)
            }
            Shape::Circle { center, radius } => {
                polyline(&mut c, &arc_points(*center, *radius, 0.0, std::f64::consts::TAU), true)
            }
            Shape::Text { anchor, height, rotation, content, centered } => {
                text(&mut c, *anchor, *height, *rotation, content, *centered)
            }
            Shape::Door { hinge, width, angle, mirrored, open_deg } => {
                let open = open_deg.to_radians() * if *mirrored { -1.0 } else { 1.0 };
                let tip = *hinge + Point::from_angle(angle + open) * *width;
                let start = if *mirrored { angle + open } else { *angle };
                polyline(&mut c, &[*hinge, tip], false);
                polyline(&mut c, &arc_points(*hinge, *width, start, open.abs()), false);
            }
            Shape::Dimension { p1, p2, offset, label, text_height } => {
                let dir = (*p2 - *p1).normalized();
                let n = dir.perp() * *offset;
                polyline(&mut c, &[*p1, *p1 + n, *p2 + n, *p2], false);
                let mut angle = dir.angle();
                if angle.abs() > std::f64::consts::FRAC_PI_2 + 1e-9 {
                    angle += std::f64::consts::PI;
                }
                let at = (*p1 + n).midpoint(*p2 + n) + Point::from_angle(angle).perp() * (text_height * 0.4);
                text(&mut c, at, *text_height, angle, label, true);
            }
        }
    }

    let mut pdf = Pdf::new();
    let (catalog, tree, page_id, content_id, font_id) =
        (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4), Ref::new(5));
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree).kids([page_id]).count(1);
    {
        let mut p = pdf.page(page_id);
        p.parent(tree).media_box(Rect::new(0.0, 0.0, page.0 as f32, page.1 as f32)).contents(content_id);
        p.resources().fonts().pair(Name(b"F1"), font_id);
    }
    pdf.type1_font(font_id).base_font(Name(b"Helvetica")).encoding_predefined(Name(b"WinAnsiEncoding"));
    pdf.stream(content_id, &c.finish());
    pdf.finish()
}

/// PNG preview obtained by rasterising the PDF export.
pub fn render_png(drawing: &Drawing, width: u32) -> Result<Vec<u8>, ExportError> {
    let pdf = hayro::hayro_syntax::Pdf::new(write_pdf(drawing)).map_err(|e| ExportError::Failed(format!("{e:?}")))?;
    let page = &pdf.pages()[0];
    let (w, h) = page.render_dimensions();
    let target = width.clamp(64, 12_000) as f32;
    let scale = (target / w).min(12_000.0 / h);
    let pixmap = hayro::render(
        page,
        &hayro::RenderCache::new(),
        &InterpreterSettings::default(),
        &hayro::RenderSettings::default(),
        &hayro::PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
    );
    pixmap.into_png().map_err(|e| ExportError::Failed(e.to_string()))
}
