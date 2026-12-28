use geometry_engine::{BBox, Point};
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::util::TransformExt as _;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache,
    InterpreterSettings, Paint, SoftMask, interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, PathEl, Point as KPoint, Rect, Shape as _};

const MAX_PATHS: usize = 400_000;
const MAX_POINTS: usize = 3_000_000;

/// A path after transformation and curve flattening.
#[derive(Clone, Debug)]
pub struct PaintedPath {
    /// Subpaths as polylines; the flag marks closed ones.
    pub subpaths: Vec<(Vec<Point>, bool)>,
    pub filled: bool,
    /// Stroke width in pixels, when stroked.
    pub stroke_width: Option<f64>,
    /// 0 is black, 1 is white.
    pub lightness: f64,
}

#[derive(Clone, Debug)]
pub struct TextRun {
    pub text: String,
    /// Baseline start, pixels.
    pub origin: Point,
    /// Baseline end, pixels.
    pub end: Point,
    /// Font size in pixels.
    pub size: f64,
}

#[derive(Default)]
pub struct VectorPage {
    pub width: f64,
    pub height: f64,
    pub paths: Vec<PaintedPath>,
    pub texts: Vec<TextRun>,
    pub images: usize,
    pub image_area: f64,
    pub glyphs: usize,
    /// True when limits were hit and content was left out.
    pub truncated: bool,
}

struct Collector {
    page: VectorPage,
    clips: Vec<BBox>,
    points: usize,
}

fn lightness(paint: &Paint<'_>) -> f64 {
    match paint {
        Paint::Color(c) => {
            let [r, g, b, a] = c.to_rgba().to_rgba8();
            let l = (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)) / 255.0;
            1.0 - (1.0 - l) * f64::from(a) / 255.0
        }
        // Patterns are hatching or texture: treat as mid grey.
        Paint::Pattern(_) => 0.5,
    }
}

fn point(p: KPoint) -> Point {
    Point::new(p.x, p.y)
}

impl Collector {
    fn clip_box(&self) -> Option<BBox> {
        self.clips.last().copied()
    }

    fn flatten(&mut self, path: &BezPath, transform: Affine) -> Vec<(Vec<Point>, bool)> {
        let mut subpaths: Vec<(Vec<Point>, bool)> = Vec::new();
        let mut current: Vec<Point> = Vec::new();
        let device = transform * path.clone();
        let points = &mut self.points;
        hayro::kurbo::flatten(device.elements().iter().copied(), 0.25, |el| {
            if *points >= MAX_POINTS {
                return;
            }
            match el {
                PathEl::MoveTo(p) => {
                    if current.len() > 1 {
                        subpaths.push((std::mem::take(&mut current), false));
                    }
                    current = vec![point(p)];
                }
                PathEl::LineTo(p) => {
                    let p = point(p);
                    if current.last().is_none_or(|q| q.distance(p) > 1e-6) {
                        current.push(p);
                        *points += 1;
                    }
                }
                PathEl::ClosePath => {
                    if current.len() > 2 {
                        if current.first() == current.last() {
                            current.pop();
                        }
                        subpaths.push((std::mem::take(&mut current), true));
                    } else {
                        current.clear();
                    }
                }
                _ => {}
            }
        });
        if current.len() > 1 {
            let closed = current.len() > 3 && current[0].distance(current[current.len() - 1]) < 1e-6;
            if closed {
                current.pop();
            }
            subpaths.push((current, closed));
        }
        subpaths
    }
}

impl<'a> Device<'a> for Collector {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        if self.page.paths.len() >= MAX_PATHS || self.points >= MAX_POINTS {
            self.page.truncated = true;
            return;
        }
        let scale = props.transform.determinant().abs().sqrt();
        let (filled, stroke_width) = match mode {
            DrawMode::Fill(_) => (true, None),
            DrawMode::Stroke(s) => (false, Some(f64::from(s.line_width) * scale)),
            DrawMode::FillAndStroke(_, s) => (true, Some(f64::from(s.line_width) * scale)),
            DrawMode::Invisible => return,
        };
        let subpaths = self.flatten(path, props.transform);
        if subpaths.is_empty() {
            return;
        }
        if let Some(clip) = self.clip_box() {
            let bounds = BBox::from_points(subpaths.iter().flat_map(|s| s.0.iter().copied()));
            if !bounds.intersects(&clip.expanded(1.0)) {
                return;
            }
        }
        self.page.paths.push(PaintedPath { subpaths, filled, stroke_width, lightness: lightness(&props.paint) });
    }

    fn push_clip_path(&mut self, clip: &ClipPath) {
        let b: Rect = clip.path.bounding_box();
        let mut next = BBox::from_points([Point::new(b.x0, b.y0), Point::new(b.x1, b.y1)]);
        if let Some(outer) = self.clip_box() {
            next = BBox {
                min: Point::new(next.min.x.max(outer.min.x), next.min.y.max(outer.min.y)),
                max: Point::new(next.max.x.min(outer.max.x), next.max.y.min(outer.max.y)),
            };
        }
        self.clips.push(next);
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}

    fn pop_transparency_group(&mut self) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        let visible = !matches!(mode, DrawMode::Invisible);
        for g in run.glyphs() {
            self.page.glyphs += 1;
            // Invisible text is usually an OCR layer over a scan.
            if !visible || self.page.texts.len() >= MAX_PATHS {
                continue;
            }
            let Some(text) = g.as_unicode() else { continue };
            let text: String = match &text {
                hayro::hayro_interpret::hayro_cmap::BfString::Char(c) => c.to_string(),
                hayro::hayro_interpret::hayro_cmap::BfString::String(s) => s.clone(),
            };
            let t = props.transform * g.transform();
            let origin = point(t * KPoint::ORIGIN);
            let advance = match &**g {
                Glyph::Outline(o) => f64::from(o.advance_width().unwrap_or(550.0)),
                Glyph::Type3(_) => 550.0,
            };
            let end = point(t * KPoint::new(advance, 0.0));
            let size = point(t * KPoint::new(0.0, 1000.0)).distance(origin);
            if !(size.is_finite() && size > 0.5 && origin.is_finite()) {
                continue;
            }
            // Join with the previous glyph when it continues the same baseline.
            if let Some(last) = self.page.texts.last_mut() {
                let dir = (last.end - last.origin).normalized();
                let gap = (origin - last.end).dot(dir);
                let off = dir.cross(origin - last.end).abs();
                if (last.size - size).abs() < 0.1 * size && off < 0.2 * size && gap > -0.3 * size && gap < 0.9 * size
                {
                    if gap > 0.2 * size && !last.text.ends_with(' ') && text != " " {
                        last.text.push(' ');
                    }
                    last.text.push_str(&text);
                    last.end = end;
                    continue;
                }
            }
            if !text.trim().is_empty() {
                self.page.texts.push(TextRun { text, origin, end, size });
            }
        }
    }

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.page.images += 1;
        let (w, h) = (f64::from(image.width()), f64::from(image.height()));
        self.page.image_area += (props.transform.determinant().abs() * w * h).min(self.page.width * self.page.height);
    }
}

pub(crate) fn extract<'a>(pdf: &'a Pdf, page: &Page<'a>, scale: f64) -> VectorPage {
    let (w, h) = page.render_dimensions();
    let (width, height) = (f64::from(w) * scale, f64::from(h) * scale);
    let transform = Affine::scale(scale) * page.initial_transform(true).to_kurbo();
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        transform,
        Rect::new(0.0, 0.0, width, height),
        &cache,
        pdf.xref(),
        InterpreterSettings::default(),
    );
    let mut collector = Collector {
        page: VectorPage { width, height, ..Default::default() },
        clips: vec![BBox { min: Point::ZERO, max: Point::new(width, height) }],
        points: 0,
    };
    interpret_page(page, &mut context, &mut collector);
    for t in &mut collector.page.texts {
        t.text = t.text.trim().to_string();
    }
    collector.page
}
