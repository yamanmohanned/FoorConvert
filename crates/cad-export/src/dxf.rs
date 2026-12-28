//! AutoCAD R2000 (AC1015) ASCII DXF writer.

use std::collections::BTreeMap;
use std::fmt::Write;

use document_model::Unit;
use document_model::geom::Point;

use crate::drawing::{Drawing, Item, Shape};

const APP: &str = "FLOORCONVERT";

struct Writer {
    out: String,
    handle: u32,
}

impl Writer {
    fn tag(&mut self, code: i32, value: impl std::fmt::Display) {
        let _ = write!(self.out, "{code:>3}\n{value}\n");
    }

    fn real(&mut self, code: i32, value: f64) {
        let v = if value.abs() < 5e-7 { 0.0 } else { value };
        let _ = write!(self.out, "{code:>3}\n{v:.6}\n");
    }

    fn point(&mut self, code: i32, p: Point) {
        self.real(code, p.x);
        self.real(code + 10, p.y);
        self.real(code + 20, 0.0);
    }

    fn next(&mut self) -> String {
        self.handle += 1;
        format!("{:X}", self.handle)
    }

    fn section(&mut self, name: &str) {
        self.tag(0, "SECTION");
        self.tag(2, name);
    }

    fn end_section(&mut self) {
        self.tag(0, "ENDSEC");
    }

    fn table(&mut self, name: &str, handle: &str, count: usize) {
        self.tag(0, "TABLE");
        self.tag(2, name);
        self.tag(5, handle);
        self.tag(330, "0");
        self.tag(100, "AcDbSymbolTable");
        self.tag(70, count);
    }

    /// Common header of a symbol table record.
    fn record(&mut self, kind: &str, owner: &str, subclass: &str, name: &str) -> String {
        let handle = self.next();
        self.tag(0, kind);
        self.tag(if kind == "DIMSTYLE" { 105 } else { 5 }, &handle);
        self.tag(330, owner);
        self.tag(100, "AcDbSymbolTableRecord");
        self.tag(100, subclass);
        self.tag(2, name);
        handle
    }

    /// Common header of a graphical entity.
    fn entity(&mut self, kind: &str, owner: &str, layer: &str, subclass: &str) {
        let handle = self.next();
        self.tag(0, kind);
        self.tag(5, handle);
        self.tag(330, owner);
        self.tag(100, "AcDbEntity");
        self.tag(8, layer);
        if !subclass.is_empty() {
            self.tag(100, subclass);
        }
    }

    fn xdata(&mut self, meta: Option<&str>) {
        if let Some(m) = meta {
            self.tag(1001, APP);
            self.tag(1000, clean(m));
        }
    }

    fn line(&mut self, owner: &str, layer: &str, a: Point, b: Point, meta: Option<&str>) {
        self.entity("LINE", owner, layer, "AcDbLine");
        self.point(10, a);
        self.point(11, b);
        self.xdata(meta);
    }

    fn arc(
        &mut self,
        owner: &str,
        layer: &str,
        center: Point,
        radius: f64,
        start: f64,
        sweep: f64,
        meta: Option<&str>,
    ) {
        if sweep >= std::f64::consts::TAU - 1e-9 {
            self.entity("CIRCLE", owner, layer, "AcDbCircle");
            self.point(10, center);
            self.real(40, radius);
        } else {
            self.entity("ARC", owner, layer, "AcDbCircle");
            self.point(10, center);
            self.real(40, radius);
            self.tag(100, "AcDbArc");
            self.real(50, start.to_degrees().rem_euclid(360.0));
            self.real(51, (start + sweep).to_degrees().rem_euclid(360.0));
        }
        self.xdata(meta);
    }

    fn text(
        &mut self,
        owner: &str,
        layer: &str,
        anchor: Point,
        height: f64,
        rotation: f64,
        content: &str,
        centered: bool,
        meta: Option<&str>,
    ) {
        self.entity("TEXT", owner, layer, "AcDbText");
        self.point(10, anchor);
        self.real(40, height);
        self.tag(1, clean(content));
        self.real(50, rotation.to_degrees());
        self.tag(7, "Standard");
        if centered {
            self.tag(72, 1);
            self.point(11, anchor);
        }
        self.tag(100, "AcDbText");
        self.xdata(meta);
    }
}

/// Strip control characters and escape non-ASCII for the ANSI code page.
fn clean(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().take(250) {
        match c {
            c if c.is_control() => out.push(' '),
            c if c.is_ascii() => out.push(c),
            c => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    let _ = write!(out, "\\U+{u:04X}");
                }
            }
        }
    }
    out
}

fn door_block_name(open_deg: f64, mirrored: bool) -> String {
    format!("FC_DOOR_{}{}", if mirrored { "R" } else { "L" }, open_deg.round() as i64)
}

/// Geometry of a dimension: feet of the extension lines on the dimension line,
/// text position and text angle.
fn dimension_geometry(p1: Point, p2: Point, offset: f64, text_height: f64) -> (Point, Point, Point, f64) {
    let dir = (p2 - p1).normalized();
    let n = dir.perp() * offset;
    let (a, b) = (p1 + n, p2 + n);
    let mut angle = dir.angle();
    if angle > std::f64::consts::FRAC_PI_2 + 1e-9 || angle <= -std::f64::consts::FRAC_PI_2 + 1e-9 {
        angle += std::f64::consts::PI;
    }
    let up = Point::from_angle(angle).perp();
    (a, b, a.midpoint(b) + up * (text_height * 0.4), angle)
}

pub fn write_dxf(drawing: &Drawing) -> String {
    let mut w = Writer { out: String::with_capacity(drawing.shapes.len() * 160 + 4096), handle: 0x2F };
    let bbox = drawing.bbox();
    let (min, max) = if bbox.is_empty() { (Point::ZERO, Point::ZERO) } else { (bbox.min, bbox.max) };
    let insunits = match drawing.unit {
        None => 0,
        Some(Unit::In) => 1,
        Some(Unit::Ft) => 2,
        Some(Unit::Mm) => 4,
        Some(Unit::Cm) => 5,
        Some(Unit::M) => 6,
    };

    // Fixed handles for tables and the model / paper space records.
    let (vport_t, ltype_t, layer_t, style_t, view_t, ucs_t, appid_t, dim_t, block_t) =
        ("8", "5", "2", "3", "6", "7", "9", "A", "1");
    let dimension_text = drawing
        .shapes
        .iter()
        .find_map(|item| match item.shape {
            Shape::Dimension { text_height, .. } => Some(text_height),
            _ => None,
        })
        .unwrap_or(2.5);
    let model = "1F";
    let paper = "1B";

    // Blocks: door leaves and one anonymous block per dimension.
    let mut doors: BTreeMap<String, (f64, bool)> = BTreeMap::new();
    let mut dimensions: Vec<&Item> = Vec::new();
    for item in &drawing.shapes {
        match item.shape {
            Shape::Door { open_deg, mirrored, .. } => {
                doors.insert(door_block_name(open_deg, mirrored), (open_deg, mirrored));
            }
            Shape::Dimension { .. } => dimensions.push(item),
            _ => {}
        }
    }
    let block_names: Vec<String> =
        doors.keys().cloned().chain((0..dimensions.len()).map(|i| format!("*D{}", i + 1))).collect();

    let mut layer_names: Vec<(String, u8)> = drawing.layer_colors.clone();
    for item in &drawing.shapes {
        if !layer_names.iter().any(|(n, _)| *n == item.layer) {
            layer_names.push((item.layer.clone(), 7));
        }
    }

    // Body first so that the handle seed is known for the header.
    let mut b = Writer { out: String::new(), handle: w.handle };

    b.section("TABLES");
    b.table("VPORT", vport_t, 1);
    b.record("VPORT", vport_t, "AcDbViewportTableRecord", "*Active");
    b.tag(70, 0);
    b.real(10, 0.0);
    b.real(20, 0.0);
    b.real(11, 1.0);
    b.real(21, 1.0);
    b.real(12, (min.x + max.x) / 2.0);
    b.real(22, (min.y + max.y) / 2.0);
    b.real(40, ((max.y - min.y) * 1.1).max(1.0));
    b.real(41, 1.6);
    b.tag(0, "ENDTAB");

    b.table("LTYPE", ltype_t, 3);
    for (name, desc) in [("ByBlock", ""), ("ByLayer", ""), ("Continuous", "Solid line")] {
        b.record("LTYPE", ltype_t, "AcDbLinetypeTableRecord", name);
        b.tag(70, 0);
        b.tag(3, desc);
        b.tag(72, 65);
        b.tag(73, 0);
        b.real(40, 0.0);
    }
    b.tag(0, "ENDTAB");

    b.table("LAYER", layer_t, layer_names.len() + 1);
    for (name, color) in std::iter::once(&("0".to_string(), 7u8)).chain(layer_names.iter()) {
        b.record("LAYER", layer_t, "AcDbLayerTableRecord", name);
        b.tag(70, 0);
        b.tag(62, color);
        b.tag(6, "Continuous");
        b.tag(370, -3);
        b.tag(390, "F");
    }
    b.tag(0, "ENDTAB");

    b.table("STYLE", style_t, 1);
    b.record("STYLE", style_t, "AcDbTextStyleTableRecord", "Standard");
    b.tag(70, 0);
    b.real(40, 0.0);
    b.real(41, 1.0);
    b.real(50, 0.0);
    b.tag(71, 0);
    b.real(42, 2.5);
    b.tag(3, "txt");
    b.tag(4, "");
    b.tag(0, "ENDTAB");

    b.table("VIEW", view_t, 0);
    b.tag(0, "ENDTAB");
    b.table("UCS", ucs_t, 0);
    b.tag(0, "ENDTAB");

    b.table("APPID", appid_t, 2);
    for name in ["ACAD", APP] {
        b.record("APPID", appid_t, "AcDbRegAppTableRecord", name);
        b.tag(70, 0);
    }
    b.tag(0, "ENDTAB");

    b.table("DIMSTYLE", dim_t, 1);
    b.tag(100, "AcDbDimStyleTable");
    b.record("DIMSTYLE", dim_t, "AcDbDimStyleTableRecord", "Standard");
    b.tag(70, 0);
    b.real(40, 1.0);
    b.real(41, dimension_text * 0.6);
    b.real(42, dimension_text * 0.25);
    b.real(44, dimension_text * 0.5);
    b.real(140, dimension_text);
    b.real(147, dimension_text * 0.25);
    b.tag(0, "ENDTAB");

    b.table("BLOCK_RECORD", block_t, block_names.len() + 2);
    for (name, handle) in [("*Model_Space", model), ("*Paper_Space", paper)] {
        b.tag(0, "BLOCK_RECORD");
        b.tag(5, handle);
        b.tag(330, block_t);
        b.tag(100, "AcDbSymbolTableRecord");
        b.tag(100, "AcDbBlockTableRecord");
        b.tag(2, name);
    }
    let records: Vec<String> =
        block_names.iter().map(|name| b.record("BLOCK_RECORD", block_t, "AcDbBlockTableRecord", name)).collect();
    b.tag(0, "ENDTAB");
    b.end_section();

    let begin_block = |b: &mut Writer, owner: &str, name: &str, flags: u8| {
        b.entity("BLOCK", owner, "0", "AcDbBlockBegin");
        b.tag(2, name);
        b.tag(70, flags);
        b.point(10, Point::ZERO);
        b.tag(3, name);
        b.tag(1, "");
    };
    let end_block = |b: &mut Writer, owner: &str| b.entity("ENDBLK", owner, "0", "AcDbBlockEnd");

    b.section("BLOCKS");
    for (name, owner) in [("*Model_Space", model), ("*Paper_Space", paper)] {
        begin_block(&mut b, owner, name, 0);
        end_block(&mut b, owner);
    }
    for (i, name) in block_names.iter().enumerate() {
        let owner = records[i].clone();
        if let Some(&(open_deg, mirrored)) = doors.get(name) {
            // Unit door: hinge at the origin, closed leaf along +X.
            let open = open_deg.to_radians() * if mirrored { -1.0 } else { 1.0 };
            begin_block(&mut b, &owner, name, 0);
            b.line(&owner, "0", Point::ZERO, Point::from_angle(open), None);
            let start = if mirrored { open } else { 0.0 };
            b.arc(&owner, "0", Point::ZERO, 1.0, start, open.abs(), None);
        } else {
            let item = dimensions[i - doors.len()];
            let Shape::Dimension { p1, p2, offset, ref label, text_height } = item.shape else { continue };
            let (a, c, text_at, angle) = dimension_geometry(p1, p2, offset, text_height);
            begin_block(&mut b, &owner, name, 1);
            b.line(&owner, &item.layer, a, c, None);
            b.line(&owner, &item.layer, p1, a, None);
            b.line(&owner, &item.layer, p2, c, None);
            let tick = Point::from_angle(angle + std::f64::consts::FRAC_PI_4) * (text_height * 0.5);
            b.line(&owner, &item.layer, a - tick, a + tick, None);
            b.line(&owner, &item.layer, c - tick, c + tick, None);
            b.text(&owner, &item.layer, text_at, text_height, angle, label, true, None);
        }
        end_block(&mut b, &owner);
    }
    b.end_section();

    b.section("ENTITIES");
    let mut dim_index = 0;
    for item in &drawing.shapes {
        let layer = item.layer.as_str();
        let meta = item.meta.as_deref();
        match &item.shape {
            Shape::Line { a, b: c } => b.line(model, layer, *a, *c, meta),
            Shape::Polyline { points, closed } => {
                b.entity("LWPOLYLINE", model, layer, "AcDbPolyline");
                b.tag(90, points.len());
                b.tag(70, i32::from(*closed));
                for p in points {
                    b.real(10, p.x);
                    b.real(20, p.y);
                }
                b.xdata(meta);
            }
            Shape::Arc { center, radius, start, sweep } => {
                b.arc(model, layer, *center, *radius, *start, *sweep, meta)
            }
            Shape::Circle { center, radius } => {
                b.entity("CIRCLE", model, layer, "AcDbCircle");
                b.point(10, *center);
                b.real(40, *radius);
                b.xdata(meta);
            }
            Shape::Text { anchor, height, rotation, content, centered } => {
                b.text(model, layer, *anchor, *height, *rotation, content, *centered, meta)
            }
            Shape::Door { hinge, width, angle, mirrored, open_deg } => {
                b.entity("INSERT", model, layer, "AcDbBlockReference");
                b.tag(2, door_block_name(*open_deg, *mirrored));
                b.point(10, *hinge);
                for code in [41, 42, 43] {
                    b.real(code, *width);
                }
                b.real(50, angle.to_degrees().rem_euclid(360.0));
                b.xdata(meta);
            }
            Shape::Dimension { p1, p2, offset, label, text_height } => {
                dim_index += 1;
                let (_, foot2, text_at, _) = dimension_geometry(*p1, *p2, *offset, *text_height);
                b.entity("DIMENSION", model, layer, "AcDbDimension");
                b.tag(2, format!("*D{dim_index}"));
                b.point(10, foot2);
                b.point(11, text_at);
                b.tag(70, 33);
                b.tag(1, clean(label));
                b.tag(3, "Standard");
                b.tag(100, "AcDbAlignedDimension");
                b.point(13, *p1);
                b.point(14, *p2);
                b.xdata(meta);
            }
        }
    }
    b.end_section();

    b.section("OBJECTS");
    b.tag(0, "DICTIONARY");
    b.tag(5, "C");
    b.tag(330, "0");
    b.tag(100, "AcDbDictionary");
    b.tag(281, 1);
    b.tag(3, "ACAD_GROUP");
    b.tag(350, "D");
    b.tag(3, "ACAD_PLOTSTYLENAME");
    b.tag(350, "E");
    b.tag(0, "DICTIONARY");
    b.tag(5, "D");
    b.tag(330, "C");
    b.tag(100, "AcDbDictionary");
    b.tag(281, 1);
    b.tag(0, "ACDBDICTIONARYWDFLT");
    b.tag(5, "E");
    b.tag(330, "C");
    b.tag(100, "AcDbDictionary");
    b.tag(281, 1);
    b.tag(3, "Normal");
    b.tag(350, "F");
    b.tag(100, "AcDbDictionaryWithDefault");
    b.tag(340, "F");
    b.tag(0, "ACDBPLACEHOLDER");
    b.tag(5, "F");
    b.tag(330, "E");
    b.end_section();
    b.tag(0, "EOF");

    w.section("HEADER");
    w.tag(9, "$ACADVER");
    w.tag(1, "AC1015");
    w.tag(9, "$DWGCODEPAGE");
    w.tag(3, "ANSI_1252");
    w.tag(9, "$HANDSEED");
    w.tag(5, format!("{:X}", b.handle + 1));
    w.tag(9, "$INSUNITS");
    w.tag(70, insunits);
    w.tag(9, "$MEASUREMENT");
    w.tag(70, i32::from(!matches!(drawing.unit, Some(Unit::In | Unit::Ft))));
    w.tag(9, "$EXTMIN");
    w.point(10, min);
    w.tag(9, "$EXTMAX");
    w.point(10, max);
    // Applications redraw dimensions from these variables, so they must match
    // the drawing's scale rather than the 2.5 unit default.
    w.tag(9, "$DIMSCALE");
    w.real(40, 1.0);
    for (name, value) in [
        ("$DIMTXT", dimension_text),
        ("$DIMASZ", dimension_text * 0.6),
        ("$DIMEXE", dimension_text * 0.5),
        ("$DIMEXO", dimension_text * 0.25),
        ("$DIMGAP", dimension_text * 0.25),
    ] {
        w.tag(9, name);
        w.real(40, value);
    }
    w.end_section();
    w.section("CLASSES");
    w.end_section();
    w.out.push_str(&b.out);
    w.out
}
