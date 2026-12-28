//! Golden geometry: the fixture drawing must keep converting to the same
//! entities. The fixture is a synthetic plan from `ml/synthetic-generator`
//! (seed 2, clean; text set in DejaVu Sans).
//!
//! After an intended change, review the difference and rewrite the expected
//! file with `UPDATE_GOLDEN=1 cargo test -p application-core --test golden`.

use std::path::Path;

use application_core::pipeline::{ConvertOptions, Progress, convert};
use application_core::source::SourceAsset;
use document_model::geom::Point;
use document_model::{Document, EntityKind, WallAxis};

/// Plan units (working-image pixels) a coordinate may move.
const TOLERANCE: f64 = 1.5;

#[derive(Debug, PartialEq)]
struct Item {
    name: String,
    values: Vec<f64>,
}

fn items(doc: &Document) -> Vec<Item> {
    let xy = |points: &[Point]| points.iter().flat_map(|p| [p.x, p.y]).collect::<Vec<f64>>();
    // Endpoint order carries no meaning for spans.
    let span = |a: Point, b: Point| if (a.x, a.y) <= (b.x, b.y) { xy(&[a, b]) } else { xy(&[b, a]) };
    let mut out: Vec<Item> = doc
        .entities
        .values()
        .map(|e| {
            let (name, values) = match &e.kind {
                EntityKind::Wall { axis: WallAxis::Line(s), thickness } => {
                    let mut v = span(s.a, s.b);
                    v.push(*thickness);
                    ("wall".to_string(), v)
                }
                EntityKind::Door { door } => (format!("door leaves {}", door.leaves), span(door.span.a, door.span.b)),
                EntityKind::Window { span: s } => ("window".to_string(), span(s.a, s.b)),
                EntityKind::Opening { span: s } => ("opening".to_string(), span(s.a, s.b)),
                EntityKind::Room { outline, label } => {
                    let b = e.kind.bbox();
                    (format!("room {label}"), vec![b.min.x, b.min.y, b.max.x, b.max.y, outline.area().sqrt()])
                }
                EntityKind::Dimension { p1, p2, stated_mm, .. } => {
                    (format!("dimension {}", stated_mm.map_or(0, |v| v as i64)), span(*p1, *p2))
                }
                other => {
                    let b = other.bbox();
                    (other.type_name().to_string(), vec![b.min.x, b.min.y, b.max.x, b.max.y])
                }
            };
            Item { name, values }
        })
        .collect();
    out.sort_by(|a, b| {
        a.name.cmp(&b.name).then_with(|| {
            let key = |v: &[f64]| v.iter().map(|x| (x / 8.0).round() as i64).collect::<Vec<_>>();
            key(&a.values).cmp(&key(&b.values))
        })
    });
    out
}

fn render(items: &[Item]) -> String {
    items
        .iter()
        .map(|i| {
            let values: Vec<String> = i.values.iter().map(|v| format!("{v:.1}")).collect();
            format!("{}|{}\n", i.name, values.join(" "))
        })
        .collect()
}

fn parse(text: &str) -> Vec<Item> {
    text.lines()
        .map(|line| {
            let (name, values) = line.split_once('|').expect("name|values");
            let values = values.split_whitespace().map(|v| v.parse().expect("number")).collect();
            Item { name: name.to_string(), values }
        })
        .collect()
}

#[test]
fn fixture_converts_to_the_expected_geometry() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let bytes = std::fs::read(fixtures.join("plan.png")).expect("fixture");
    let source = SourceAsset::new("plan.png", bytes).expect("source");
    let converted = convert(&source, &ConvertOptions::default(), &Progress::silent()).expect("conversion");
    let found = items(&converted.document);
    let path = fixtures.join("plan.golden.txt");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, render(&found)).expect("write golden");
        return;
    }
    let expected = parse(&std::fs::read_to_string(&path).expect("golden file"));
    let names = |v: &[Item]| v.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&found), names(&expected), "found:\n{}", render(&found));
    for (f, e) in found.iter().zip(&expected) {
        let close = f.values.len() == e.values.len()
            && f.values.iter().zip(&e.values).all(|(a, b)| (a - b).abs() <= TOLERANCE);
        assert!(close, "{} moved: found {:?}, expected {:?}", f.name, f.values, e.values);
    }
}
