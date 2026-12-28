//! Drawings generated in code, shared by the integration tests.
#![allow(dead_code)]

use std::f64::consts::FRAC_PI_2;
use std::io::Cursor;

use application_core::{ConvertOptions, Progress, SourceAsset, convert};
use document_model::Document;
use image::{GrayImage, ImageFormat, Luma};

pub const W: u32 = 900;
pub const H: u32 = 650;

pub struct Sheet(pub GrayImage);

impl Sheet {
    pub fn new() -> Self {
        Self(GrayImage::from_pixel(W, H, Luma([255])))
    }

    pub fn rect(&mut self, x0: u32, y0: u32, x1: u32, y1: u32, value: u8) {
        for y in y0..y1 {
            for x in x0..x1 {
                self.0.put_pixel(x, y, Luma([value]));
            }
        }
    }

    pub fn dot(&mut self, x: f64, y: f64, radius: f64) {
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

    pub fn line(&mut self, a: (f64, f64), b: (f64, f64)) {
        let n = ((b.0 - a.0).hypot(b.1 - a.1) * 2.0).ceil().max(1.0) as usize;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            self.dot(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, 1.2);
        }
    }

    pub fn arc(&mut self, c: (f64, f64), radius: f64, from: f64, to: f64) {
        let n = (radius * (to - from).abs() * 2.0).ceil() as usize;
        for i in 0..=n {
            let a = from + (to - from) * i as f64 / n as f64;
            self.dot(c.0 + radius * a.cos(), c.1 + radius * a.sin(), 1.2);
        }
    }

    pub fn png(&self) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        self.0.write_to(&mut bytes, ImageFormat::Png).expect("encode test drawing");
        bytes.into_inner()
    }

    pub fn convert(&self) -> Document {
        let source = SourceAsset::new("test.png", self.png()).expect("accept PNG");
        convert(&source, &ConvertOptions::default(), &Progress::silent()).expect("convert").document
    }
}

/// Two rooms: a 20 px facade, a 12 px partition with a door, a window in the
/// top facade.
pub fn solid_plan() -> Sheet {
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
