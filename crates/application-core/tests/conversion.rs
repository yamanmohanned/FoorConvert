//! End-to-end regression tests on small drawings generated in code.

use std::f64::consts::{FRAC_PI_2, TAU};
use std::io::Cursor;

use application_core::{ConvertOptions, Progress, SourceAsset, convert};
use document_model::{ColumnShape, Document, EntityKind, Hinge, WallAxis};
use image::{GrayImage, ImageFormat, Luma};

const W: u32 = 900;
const H: u32 = 650;

struct Sheet(GrayImage);

impl Sheet {
    fn new() -> Self {
        Self(GrayImage::from_pixel(W, H, Luma([255])))
    }

    fn rect(&mut self, x0: u32, y0: u32, x1: u32, y1: u32, value: u8) {
        for y in y0..y1 {
            for x in x0..x1 {
                self.0.put_pixel(x, y, Luma([value]));
            }
        }
    }

    fn dot(&mut self, x: f64, y: f64, radius: f64) {
        let r = radius.ceil() as i64 + 1;
        for dy in -r..=r {
            for dx in -r..=r {
                let (px, py) = (x.round() as i64 + dx, y.round() as i64 + dy);
                let d = ((px as f64 - x).powi(2) + (py as f64 - y).powi(2)).sqrt();
                if d <= radius && px >= 0 && py >= 0 && px < i64::from(W) && py < i64::from(H) {
                    self.0.put_pixel(px as u32, py as u32, Luma([0]));
                }
            }
        }
    }

    fn line(&mut self, a: (f64, f64), b: (f64, f64)) {
        let n = ((b.0 - a.0).hypot(b.1 - a.1) * 2.0).ceil().max(1.0) as usize;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            self.dot(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, 1.2);
        }
    }

    fn arc(&mut self, c: (f64, f64), radius: f64, from: f64, to: f64) {
        let n = (radius * (to - from).abs() * 2.0).ceil() as usize;
        for i in 0..=n {
            let a = from + (to - from) * i as f64 / n as f64;
            self.dot(c.0 + radius * a.cos(), c.1 + radius * a.sin(), 1.2);
        }
    }

    fn convert(&self) -> Document {
        let mut bytes = Cursor::new(Vec::new());
        self.0.write_to(&mut bytes, ImageFormat::Png).expect("encode test drawing");
        let source = SourceAsset::new("test.png", bytes.into_inner()).expect("accept PNG");
        convert(&source, &ConvertOptions::default(), &Progress::silent()).expect("convert").document
    }
}

/// Two rooms: a 20 px facade, a 12 px partition with a door, a window in the
/// top facade.
fn solid_plan() -> Sheet {
    let mut s = Sheet::new();
    // Facade 100..800 x 100..550.
    s.rect(100, 100, 800, 550, 0);
    s.rect(120, 120, 780, 530, 255);
    // Partition at x 444..456.
    s.rect(444, 120, 456, 530, 0);
    // Door gap y 250..350 with the leaf opening into the right room.
    s.rect(444, 250, 456, 350, 255);
    s.line((450.0, 250.0), (550.0, 250.0));
    s.arc((450.0, 250.0), 100.0, 0.0, FRAC_PI_2);
    // Window gap x 200..340 in the top facade with three glazing lines.
    s.rect(200, 100, 340, 120, 255);
    for y in [101.0, 110.0, 119.0] {
        s.line((200.0, y), (340.0, y));
    }
    s
}

/// The same building drawn with outline walls.
fn outline_plan() -> Sheet {
    let mut s = Sheet::new();
    let h = |s: &mut Sheet, x0: f64, x1: f64, y: f64| s.line((x0, y), (x1, y));
    let v = |s: &mut Sheet, y0: f64, y1: f64, x: f64| s.line((x, y0), (x, y1));
    // Outer faces.
    h(&mut s, 100.0, 800.0, 101.0);
    h(&mut s, 100.0, 800.0, 549.0);
    v(&mut s, 101.0, 549.0, 101.0);
    v(&mut s, 101.0, 549.0, 799.0);
    // Inner faces, broken where the partition joins.
    for y in [119.0, 531.0] {
        h(&mut s, 119.0, 444.0, y);
        h(&mut s, 456.0, 781.0, y);
    }
    v(&mut s, 119.0, 531.0, 119.0);
    v(&mut s, 119.0, 531.0, 781.0);
    // Partition with its door gap.
    for x in [444.0, 456.0] {
        v(&mut s, 119.0, 250.0, x);
        v(&mut s, 350.0, 531.0, x);
    }
    h(&mut s, 444.0, 456.0, 250.0);
    h(&mut s, 444.0, 456.0, 350.0);
    s.line((450.0, 250.0), (550.0, 250.0));
    s.arc((450.0, 250.0), 100.0, 0.0, FRAC_PI_2);
    // Window: the faces run through, one line in the middle, jamb caps.
    h(&mut s, 200.0, 340.0, 110.0);
    v(&mut s, 101.0, 119.0, 200.0);
    v(&mut s, 101.0, 119.0, 340.0);
    s
}

fn count(doc: &Document, name: &str) -> usize {
    doc.entities.values().filter(|e| e.kind.type_name() == name).count()
}

fn walls(doc: &Document) -> Vec<(f64, f64)> {
    doc.entities
        .values()
        .filter_map(|e| match e.kind {
            EntityKind::Wall { axis: WallAxis::Line(s), thickness } => Some((s.length(), thickness)),
            _ => None,
        })
        .collect()
}

fn assert_two_rooms_door_and_window(doc: &Document) {
    assert_eq!(count(doc, "door"), 1, "{:?}", doc.recognition.notes);
    assert_eq!(count(doc, "window"), 1);
    assert_eq!(count(doc, "room"), 2);
    for e in doc.entities.values() {
        match &e.kind {
            EntityKind::Door { door } => {
                // Plan coordinates are y-up: the hinge is the upper jamb.
                let hinge = match door.hinge {
                    Hinge::A => door.span.a,
                    Hinge::B => door.span.b,
                };
                assert!((hinge.x - 450.0).abs() < 4.0, "{hinge:?}");
                assert!((hinge.y - 400.0).abs() < 4.0, "{hinge:?}");
                assert!((door.span.a.distance(door.span.b) - 100.0).abs() < 5.0);
                assert_eq!(door.open_angle_deg, 90.0);
            }
            EntityKind::Window { span } => {
                assert!((span.a.distance(span.b) - 140.0).abs() < 6.0, "{span:?}");
            }
            _ => {}
        }
    }
}

#[test]
fn solid_walls_with_door_and_window() {
    let doc = solid_plan().convert();
    assert_two_rooms_door_and_window(&doc);
    let walls = walls(&doc);
    assert!(walls.iter().any(|&(_, t)| (t - 20.0).abs() <= 2.0), "{walls:?}");
    assert!(walls.iter().any(|&(_, t)| (t - 12.0).abs() <= 2.0), "{walls:?}");
}

#[test]
fn outline_walls_with_door_and_window() {
    let doc = outline_plan().convert();
    assert_two_rooms_door_and_window(&doc);
}

#[test]
fn dimension_line_beside_a_facade_is_not_a_wall() {
    let mut s = solid_plan();
    s.line((100.0, 50.0), (800.0, 50.0));
    for x in [100.0, 800.0] {
        s.line((x - 9.0, 59.0), (x + 9.0, 41.0));
    }
    let doc = s.convert();
    assert!(walls(&doc).iter().all(|&(_, t)| t < 30.0), "{:?}", walls(&doc));
}

#[test]
fn round_column_and_stair_flight() {
    let mut s = solid_plan();
    s.dot(250.0, 420.0, 14.0);
    for i in 0..7 {
        let y = 180.0 + 28.0 * f64::from(i);
        s.line((620.0, y), (740.0, y));
    }
    let doc = s.convert();
    assert_eq!(count(&doc, "column"), 1);
    assert_eq!(count(&doc, "stair"), 1);
    let round = doc.entities.values().any(|e| {
        matches!(&e.kind, EntityKind::Column { column: ColumnShape::Round { radius, .. } } if (radius - 14.0).abs() < 2.0)
    });
    assert!(round);
}

#[test]
fn curved_outline_wall_is_an_arc_wall() {
    let mut s = Sheet::new();
    s.arc((450.0, 300.0), 200.0, 0.1 * TAU, 0.4 * TAU);
    s.arc((450.0, 300.0), 216.0, 0.1 * TAU, 0.4 * TAU);
    let doc = s.convert();
    let arc = doc.entities.values().find_map(|e| match e.kind {
        EntityKind::Wall { axis: WallAxis::Arc(a), thickness } => Some((a.radius, thickness)),
        _ => None,
    });
    let (radius, thickness) = arc.expect("arc wall");
    assert!((radius - 208.0).abs() < 4.0, "{radius}");
    assert!((thickness - 18.0).abs() < 4.0, "{thickness}");
}

#[test]
fn conversion_is_deterministic() {
    let sheet = solid_plan();
    let a = serde_json::to_string(&sheet.convert()).expect("serialize");
    let b = serde_json::to_string(&sheet.convert()).expect("serialize");
    assert_eq!(a, b);
}
