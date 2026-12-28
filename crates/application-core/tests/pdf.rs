//! PDF import: native vector pages, scanned pages and page selection.

use application_core::{ConvertOptions, Progress, SourceAsset, convert};
use document_model::{Document, EntityKind, Method, WallAxis};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str};

const PAGE_W: f32 = 500.0;
const PAGE_H: f32 = 400.0;

/// A room with a partition, a door, a window, a dimension and a label,
/// drawn with native paths. PDF coordinates are y-up.
fn vector_content() -> Vec<u8> {
    let mut c = Content::new();
    c.set_fill_gray(0.0);
    // Facade 50..450 x 50..300, 10 pt thick, then the partition.
    for (x, y, w, h) in [
        (50.0, 50.0, 400.0, 10.0),
        (50.0, 290.0, 80.0, 10.0),
        (210.0, 290.0, 240.0, 10.0),
        (50.0, 60.0, 10.0, 230.0),
        (440.0, 60.0, 10.0, 230.0),
        (245.0, 60.0, 6.0, 80.0),
        (245.0, 196.0, 6.0, 94.0),
    ] {
        c.rect(x, y, w, h);
        c.fill_nonzero();
    }
    c.set_stroke_gray(0.0);
    c.set_line_width(0.6);
    // Window glazing in the top facade.
    for y in [290.3, 295.0, 299.7] {
        c.move_to(130.0, y).line_to(210.0, y).stroke();
    }
    // Door hinged at (248, 140) opening to the right: leaf and quarter arc.
    let k = 0.552_284_8 * 56.0;
    c.move_to(248.0, 140.0).line_to(304.0, 140.0).stroke();
    c.move_to(304.0, 140.0).cubic_to(304.0, 140.0 + k, 248.0 + k, 196.0, 248.0, 196.0).stroke();
    // Dimension line with ticks above the building.
    c.move_to(50.0, 330.0).line_to(450.0, 330.0).stroke();
    for x in [50.0, 450.0] {
        c.move_to(x - 5.0, 325.0).line_to(x + 5.0, 335.0).stroke();
    }
    let mut text = |x: f32, y: f32, s: &[u8]| {
        c.begin_text();
        c.set_font(Name(b"F1"), 10.0);
        c.next_line(x, y);
        c.show(Str(s));
        c.end_text();
    };
    text(236.0, 334.0, b"10000");
    text(120.0, 170.0, b"KITCHEN");
    c.finish().to_vec()
}

enum PageSpec {
    Vector,
    /// A grayscale scan filling the page.
    Scan {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
}

fn build(pages: Vec<PageSpec>) -> Vec<u8> {
    let mut pdf = Pdf::new();
    let (catalog, tree, font) = (Ref::new(1), Ref::new(2), Ref::new(3));
    let ids: Vec<(Ref, Ref, Ref)> =
        (0..pages.len() as i32).map(|i| (Ref::new(10 + i * 3), Ref::new(11 + i * 3), Ref::new(12 + i * 3))).collect();
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree).kids(ids.iter().map(|x| x.0)).count(pages.len() as i32);
    pdf.type1_font(font).base_font(Name(b"Helvetica"));
    for (spec, &(page_id, content_id, image_id)) in pages.into_iter().zip(&ids) {
        let mut page = pdf.page(page_id);
        page.parent(tree).media_box(Rect::new(0.0, 0.0, PAGE_W, PAGE_H)).contents(content_id);
        let mut resources = page.resources();
        resources.fonts().pair(Name(b"F1"), font);
        if matches!(spec, PageSpec::Scan { .. }) {
            resources.x_objects().pair(Name(b"Im1"), image_id);
        }
        resources.finish();
        page.finish();
        match spec {
            PageSpec::Vector => {
                pdf.stream(content_id, &vector_content());
            }
            PageSpec::Scan { width, height, pixels } => {
                let mut c = Content::new();
                c.save_state();
                c.transform([PAGE_W, 0.0, 0.0, PAGE_H, 0.0, 0.0]);
                c.x_object(Name(b"Im1"));
                c.restore_state();
                pdf.stream(content_id, &c.finish());
                let mut image = pdf.image_xobject(image_id, &pixels);
                image.width(width as i32).height(height as i32).bits_per_component(8);
                image.color_space().device_gray();
                image.finish();
            }
        }
    }
    let _ = Filter::FlateDecode;
    pdf.finish()
}

/// A scanned page: a filled rectangular room.
fn scan() -> PageSpec {
    let (width, height) = (1000u32, 800u32);
    let mut pixels = vec![255u8; (width * height) as usize];
    for y in 100..700 {
        for x in 100..900 {
            if !(124..876).contains(&x) || !(124..676).contains(&y) {
                pixels[(y * width + x) as usize] = 0;
            }
        }
    }
    PageSpec::Scan { width, height, pixels }
}

fn run(bytes: Vec<u8>, page: u32) -> Document {
    let source = SourceAsset::new("plan.pdf", bytes).expect("accept PDF");
    let options = ConvertOptions { page, ..Default::default() };
    convert(&source, &options, &Progress::silent()).expect("convert").document
}

fn count(doc: &Document, name: &str) -> usize {
    doc.entities.values().filter(|e| e.kind.type_name() == name).count()
}

#[test]
fn vector_page_uses_native_paths_and_text() {
    let doc = run(build(vec![PageSpec::Vector]), 0);
    assert!(doc.entities.values().any(|e| e.provenance.method == Method::VectorPdf));
    assert_eq!(count(&doc, "door"), 1, "{:?}", doc.recognition.notes);
    assert_eq!(count(&doc, "window"), 1);
    assert_eq!(count(&doc, "room"), 2);
    // 200 DPI: one point is 200/72 pixels.
    let unit = 200.0 / 72.0;
    let thick = doc
        .entities
        .values()
        .filter_map(|e| match e.kind {
            EntityKind::Wall { axis: WallAxis::Line(_), thickness } => Some(thickness / unit),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(thick.iter().any(|t| (t - 10.0).abs() < 0.6), "{thick:?}");
    assert!(thick.iter().any(|t| (t - 6.0).abs() < 0.6), "{thick:?}");
    let dimension = doc.entities.values().find_map(|e| match &e.kind {
        EntityKind::Dimension { p1, p2, stated_mm, .. } => Some((p1.distance(*p2) / unit, *stated_mm)),
        _ => None,
    });
    let (length, stated) = dimension.expect("dimension read from the text layer");
    assert_eq!(stated, Some(10000.0));
    assert!((length - 400.0).abs() < 1.5, "{length}");
    assert!(doc.entities.values().any(|e| matches!(&e.kind, EntityKind::Room { label, .. } if label == "KITCHEN")));
}

#[test]
fn scanned_page_goes_through_the_raster_path() {
    let bytes = build(vec![scan()]);
    let source = SourceAsset::new("scan.pdf", bytes.clone()).expect("accept PDF");
    assert_eq!(source.pages[0].kind, pdf_import::PageKind::Raster);
    let doc = run(bytes, 0);
    assert_eq!(count(&doc, "wall"), 4);
    assert_eq!(count(&doc, "room"), 1);
    assert!(doc.entities.values().all(|e| e.provenance.method != Method::VectorPdf));
}

#[test]
fn pages_are_selected_individually() {
    let bytes = build(vec![scan(), PageSpec::Vector]);
    let source = SourceAsset::new("set.pdf", bytes.clone()).expect("accept PDF");
    assert_eq!(source.pages.len(), 2);
    assert_eq!(count(&run(bytes.clone(), 0), "room"), 1);
    assert_eq!(count(&run(bytes, 1), "room"), 2);
}

#[test]
fn damaged_and_missing_input_is_reported() {
    for bytes in [b"%PDF-1.7\nnot really".to_vec(), b"hello".to_vec(), Vec::new()] {
        assert!(SourceAsset::new("bad.pdf", bytes).is_err());
    }
    let mut truncated = build(vec![PageSpec::Vector]);
    truncated.truncate(truncated.len() / 3);
    // Either rejected or read partially; it must not panic.
    if let Ok(source) = SourceAsset::new("cut.pdf", truncated) {
        let _ = convert(&source, &ConvertOptions::default(), &Progress::silent());
    }
    let source = SourceAsset::new("one.pdf", build(vec![PageSpec::Vector])).expect("accept PDF");
    let options = ConvertOptions { page: 5, ..Default::default() };
    assert!(convert(&source, &options, &Progress::silent()).is_err());
}
