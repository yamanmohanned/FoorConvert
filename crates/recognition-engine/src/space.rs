//! Evidence converted to plan coordinates (y up), with ink sampling.

use geometry_engine::{Arc, Point, Segment};
use image_processing::Mask;
use vectorization::{ArcFace, Blob, Evidence, Face, ThinLine};

pub struct PlanEvidence<'a> {
    pub height: f64,
    pub width: f64,
    ink: &'a Mask,
    solid: &'a Mask,
    pub faces: Vec<Face>,
    pub arc_faces: Vec<ArcFace>,
    pub lines: Vec<ThinLine>,
    pub arcs: Vec<Arc>,
    pub blobs: Vec<Blob>,
    pub glyphs: Vec<(Point, Point)>,
    pub stroke_thin: f64,
    pub solid_min: f64,
    pub line_used: Vec<bool>,
    pub arc_used: Vec<bool>,
}

fn flip_arc(a: Arc, h: f64) -> Arc {
    Arc::new(Point::new(a.center.x, h - a.center.y), a.radius, -(a.start + a.sweep), a.sweep)
}

impl<'a> PlanEvidence<'a> {
    pub fn new(e: &'a Evidence) -> Self {
        let h = e.height as f64;
        let f = |p: Point| Point::new(p.x, h - p.y);
        let seg = |s: Segment| Segment::new(f(s.a), f(s.b));
        Self {
            height: h,
            width: e.width as f64,
            ink: &e.ink,
            solid: &e.solid,
            // Mirroring reverses handedness, so the end points are swapped to
            // keep the solid on the perpendicular side.
            faces: e.faces.iter().map(|x| Face { segment: Segment::new(f(x.segment.b), f(x.segment.a)) }).collect(),
            arc_faces: e
                .arc_faces
                .iter()
                .map(|x| ArcFace { arc: flip_arc(x.arc, h), solid_outward: x.solid_outward })
                .collect(),
            lines: e.lines.iter().map(|l| ThinLine { segment: seg(l.segment), width: l.width }).collect(),
            arcs: e.arcs.iter().map(|&a| flip_arc(a, h)).collect(),
            blobs: e.blobs.iter().map(|b| Blob { outline: b.outline.iter().map(|&p| f(p)).collect() }).collect(),
            glyphs: e.glyphs.iter().map(|&(a, b)| (Point::new(a.x, h - b.y), Point::new(b.x, h - a.y))).collect(),
            stroke_thin: e.stroke.thin,
            solid_min: e.stroke.solid_min,
            line_used: vec![false; e.lines.len()],
            arc_used: vec![false; e.arcs.len()],
        }
    }

    pub fn ink_at(&self, p: Point) -> bool {
        self.ink.get(p.x.floor() as isize, (self.height - p.y).floor() as isize)
    }

    pub fn solid_at(&self, p: Point) -> bool {
        self.solid.get(p.x.floor() as isize, (self.height - p.y).floor() as isize)
    }

    fn fraction(&self, s: Segment, f: impl Fn(Point) -> bool) -> f64 {
        let n = (s.length().ceil() as usize).clamp(2, 4000);
        let hits = (0..n).filter(|&i| f(s.point_at((i as f64 + 0.5) / n as f64))).count();
        hits as f64 / n as f64
    }

    /// Fraction of the segment lying on solid material.
    pub fn solid_fraction(&self, s: Segment) -> f64 {
        self.fraction(s, |p| self.solid_at(p))
    }

    /// Fraction of the segment lying on any ink.
    pub fn ink_fraction(&self, s: Segment) -> f64 {
        self.fraction(s, |p| self.ink_at(p))
    }
}
