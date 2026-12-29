//! Text read from the pixels of raster drawings: dimension values and room
//! names. A dimension value is a suggestion until the user confirms it.

use document_model::geom::{BBox, Point, Segment};
use document_model::{Document, EntityId, EntityKind, Method, Provenance};
use image_processing::GrayImage;
use text_recognition::{MODEL_ID, Reading, Word, find_words, recognizer};

use crate::dimensions::parse_dimension;
use crate::pipeline::{ConvertError, Progress};

/// Readings below this mean character probability are discarded.
const MIN_CONFIDENCE: f32 = 0.8;
/// Upper bound on words read per page, which bounds the time spent.
const MAX_WORDS: usize = 300;

/// Read the words that can mean something: those beside a leftover line (a
/// possible dimension) and those inside a room (a possible name).
pub(crate) fn read(
    doc: &mut Document,
    glyphs: &[(Point, Point)],
    gray: &GrayImage,
    progress: &Progress,
) -> Result<(), ConvertError> {
    let boxes: Vec<[f64; 4]> = glyphs.iter().map(|(a, b)| [a.x, a.y, b.x, b.y]).collect();
    let mut words: Vec<Word> = find_words(&boxes, gray.dimensions())
        .into_iter()
        .filter(|w| (6..=90).contains(&w.size()) && (w.x1 - w.x0).max(w.y1 - w.y0) <= 16 * w.size())
        .collect();
    words.sort_by_key(|w| (w.y0, w.x0));
    words.truncate(MAX_WORDS);

    let height = f64::from(gray.height());
    let mut lines = chains(
        doc.entities
            .values()
            .filter_map(|e| match e.kind {
                EntityKind::Line { a, b } => Some((e.id, Segment::new(a, b))),
                _ => None,
            })
            .collect(),
    );
    let center = |w: &Word| Point::new(f64::from(w.x0 + w.x1) / 2.0, height - f64::from(w.y0 + w.y1) / 2.0);
    let readings = read_candidates(doc, &words, &lines, gray, &boxes, progress)?;

    let mut scales = Vec::new();
    let mut names = 0;
    for (word, reading) in words.into_iter().zip(readings) {
        let center = center(&word);
        let beside = dimension_line(&word, center, &lines, gray);
        let room = doc.entities.values().find_map(|e| match &e.kind {
            EntityKind::Room { outline, label } if label.is_empty() && outline.contains(center) => Some(e.id),
            _ => None,
        });
        if beside.is_none() && room.is_none() {
            continue;
        }
        // A letter or digit that touches linework is not part of the word, so
        // what is left would read as a shorter name or number.
        let stop = beside.map(|i| lines[i].line);
        if runs_into_linework(&word, gray, &boxes, stop.as_ref()) {
            continue;
        }
        let reading = reading.unwrap_or_else(|| recognizer().read(&word.crop(gray)));
        let Some(Reading { text, confidence }) = reading else { continue };
        if confidence < MIN_CONFIDENCE {
            continue;
        }
        if let Some(i) = beside
            && let Some(mm) = parse_dimension(&text)
        {
            let Chain { line, pieces } = lines.swap_remove(i);
            pieces.iter().for_each(|id| {
                doc.entities.remove(id);
            });
            let region = BBox::from_points([
                Point::new(f64::from(word.x0), f64::from(word.y0)),
                Point::new(f64::from(word.x1), f64::from(word.y1)),
            ]);
            let kind =
                EntityKind::Dimension { p1: line.a, p2: line.b, offset: 0.0, stated_mm: Some(mm), label: text };
            let provenance = Provenance { method: Method::Model, source_region: Some(region) };
            doc.push(kind, provenance, Some(f64::from(confidence) * 0.8));
            scales.push(mm / line.length());
        } else if let Some(id) = room
            && text.chars().filter(|c| c.is_alphabetic()).count() >= 2
            && text.chars().count() <= 40
            && let Some(entity) = doc.entities.get_mut(&id)
            && let EntityKind::Room { label, .. } = &mut entity.kind
        {
            *label = text;
            names += 1;
        }
    }
    let dimensions = scales.len();
    if dimensions + names > 0 {
        doc.recognition.model = Some(MODEL_ID.into());
        doc.recognition.notes.push(format!(
            "Read {dimensions} dimension values and {names} room names from the image. Check them against the drawing."
        ));
    }
    // A misread digit shows up as a value that implies another scale.
    let low = scales.iter().copied().fold(f64::INFINITY, f64::min);
    let high = scales.iter().copied().fold(0.0, f64::max);
    if high > 1.05 * low {
        doc.recognition
            .notes
            .push("The dimension values disagree about the scale; at least one was read or drawn wrongly.".into());
    }
    Ok(())
}

/// Read ahead, in parallel, every word that may be used. `None` for a word
/// that was not read.
fn read_candidates(
    doc: &Document,
    words: &[Word],
    lines: &[Chain],
    gray: &GrayImage,
    marks: &[[f64; 4]],
    progress: &Progress,
) -> Result<Vec<Option<Option<Reading>>>, ConvertError> {
    let height = f64::from(gray.height());
    let wanted: Vec<usize> = (0..words.len())
        .filter(|&i| {
            let word = &words[i];
            let center = Point::new(f64::from(word.x0 + word.x1) / 2.0, height - f64::from(word.y0 + word.y1) / 2.0);
            let beside = dimension_line(word, center, lines, gray);
            let in_room = || {
                doc.entities.values().any(|e| {
                    matches!(&e.kind, EntityKind::Room { outline, label } if label.is_empty() && outline.contains(center))
                })
            };
            (beside.is_some() || in_room())
                && !runs_into_linework(word, gray, marks, beside.map(|l| lines[l].line).as_ref())
        })
        .collect();
    let mut readings = vec![None; words.len()];
    // In batches, so that cancelling takes effect quickly.
    for batch in wanted.chunks(4 * text_recognition::threads()) {
        if (progress.cancelled)() {
            return Err(ConvertError::Cancelled);
        }
        let crops: Vec<GrayImage> = batch.iter().map(|&i| words[i].crop(gray)).collect();
        for (&i, reading) in batch.iter().zip(recognizer().read_all(&crops)) {
            readings[i] = Some(reading);
        }
    }
    Ok(readings)
}

/// A straight run of leftover lines. A dimension line arrives in pieces where
/// other linework crosses it.
struct Chain {
    line: Segment,
    pieces: Vec<EntityId>,
}

/// Join lines that continue one another across a small gap.
fn chains(lines: Vec<(EntityId, Segment)>) -> Vec<Chain> {
    const GAP: f64 = 30.0;
    const OFF: f64 = 4.0;
    let mut chains: Vec<Chain> = lines.into_iter().map(|(id, line)| Chain { line, pieces: vec![id] }).collect();
    // Longest first: it gives the direction the others are compared with.
    chains.sort_by(|a, b| b.line.length().total_cmp(&a.line.length()));
    let mut i = 0;
    while i < chains.len() {
        let base = chains[i].line;
        let d = base.direction();
        let along = |p: Point| (p - base.a).x * d.x + (p - base.a).y * d.y;
        let (from, to) = (0.0, base.length());
        let next = (i + 1..chains.len()).find(|&j| {
            let other = chains[j].line;
            let (a, b) = (along(other.a), along(other.b));
            other.direction().dot(d).abs() > 0.999
                && base.line_distance(other.a) <= OFF
                && base.line_distance(other.b) <= OFF
                && a.min(b) <= to + GAP
                && a.max(b) >= from - GAP
        });
        match next {
            Some(j) => {
                let other = chains.swap_remove(j);
                let low = [base.a, base.b, other.line.a, other.line.b]
                    .into_iter()
                    .min_by(|a, b| along(*a).total_cmp(&along(*b)));
                let high = [base.a, base.b, other.line.a, other.line.b]
                    .into_iter()
                    .max_by(|a, b| along(*a).total_cmp(&along(*b)));
                if let (Some(low), Some(high)) = (low, high) {
                    chains[i].line = Segment::new(low, high);
                }
                chains[i].pieces.extend(other.pieces);
            }
            None => i += 1,
        }
    }
    chains
}

/// The leftover line a word dimensions: close beside it, spanning it, and
/// either running the same way or, for level text, upright next to it.
fn dimension_line(word: &Word, center: Point, lines: &[Chain], gray: &GrayImage) -> Option<usize> {
    let half = (f64::from(word.x1 - word.x0) / 2.0, f64::from(word.y1 - word.y0) / 2.0);
    let size = f64::from(word.size());
    lines
        .iter()
        .enumerate()
        .filter_map(|(i, chain)| {
            let line = &chain.line;
            let d = line.direction();
            let upright = d.y.abs() > 0.995;
            let level = d.x.abs() > 0.995;
            if !(upright || level && !word.vertical) {
                return None;
            }
            let (along, across) = if upright { (half.1, half.0) } else { (half.0, half.1) };
            let gap = line.line_distance(center) - across;
            // A number running into its line may have lost a digit to it, and
            // no suggestion is better than a wrong one.
            if upright != word.vertical && marks_between(word, line, gray) {
                return None;
            }
            let t = line.project(center);
            // The value sits about the middle of its line, and both ends carry
            // a tick, an arrow or an extension line. A piece of a broken line
            // would give the value to the wrong length.
            (line.length() > 2.5 * along.max(size)
                && (0.3..=0.7).contains(&t)
                && gap <= 1.8 * size
                && terminated(line, line.a, gray)
                && terminated(line, line.b, gray))
            .then_some((i, gap))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Whether there is ink between the end of a word and the line it runs into.
fn marks_between(word: &Word, line: &Segment, gray: &GrayImage) -> bool {
    // Clearance kept from the line itself and its anti-aliased edge.
    const CLEAR: f64 = 3.0;
    let height = f64::from(gray.height());
    let (xs, ys) = if word.vertical {
        // Level line below or above the word, in image rows.
        let row = height - line.a.y;
        let ys = if row > f64::from(word.y1) {
            (f64::from(word.y1), row - CLEAR)
        } else {
            (row + CLEAR, f64::from(word.y0))
        };
        ((f64::from(word.x0), f64::from(word.x1)), ys)
    } else {
        let column = line.a.x;
        let xs = if column > f64::from(word.x1) {
            (f64::from(word.x1), column - CLEAR)
        } else {
            (column + CLEAR, f64::from(word.x0))
        };
        (xs, (f64::from(word.y0), f64::from(word.y1)))
    };
    let range = |(a, b): (f64, f64), limit: u32| (a.max(0.0).ceil() as u32)..(b.max(0.0).floor() as u32).min(limit);
    range(ys, gray.height()).any(|y| range(xs, gray.width()).any(|x| gray.get_pixel(x, y).0[0] < 140))
}

/// Whether linework starts right where a word ends: ink there that belongs to
/// no small mark. A dimension line the word points at is not counted.
fn runs_into_linework(word: &Word, gray: &GrayImage, marks: &[[f64; 4]], beside: Option<&Segment>) -> bool {
    let reach = (word.size() * 3).div_ceil(5);
    // Position of a line crossing the reading direction, in image pixels.
    let line = beside.and_then(|l| {
        let upright = l.direction().y.abs() > 0.995;
        (upright != word.vertical).then(|| if upright { l.a.x } else { f64::from(gray.height()) - l.a.y })
    });
    let (start, end) = if word.vertical { (word.y0, word.y1) } else { (word.x0, word.x1) };
    let limit = if word.vertical { gray.height() } else { gray.width() };
    let (near, far) = if word.vertical { (word.x0, word.x1) } else { (word.y0, word.y1) };
    let outside = (start.saturating_sub(reach)..start).chain(end..(end + reach).min(limit));
    outside
        .filter(|&along| line.is_none_or(|l| (f64::from(along) + 0.5 - l).abs() > 3.0))
        .flat_map(|along| (near..far).map(move |across| (along, across)))
        .any(|(along, across)| {
            let (x, y) = if word.vertical { (across, along) } else { (along, across) };
            let (fx, fy) = (f64::from(x), f64::from(y));
            gray.get_pixel(x, y).0[0] < 140
                && !marks.iter().any(|b| fx >= b[0] && fx < b[2] && fy >= b[1] && fy < b[3])
        })
}

/// Whether something crosses or meets the line at `end` (plan coordinates).
fn terminated(line: &Segment, end: Point, gray: &GrayImage) -> bool {
    const REACH: i64 = 8;
    let height = f64::from(gray.height());
    let (cx, cy) = (end.x.round() as i64, (height - end.y).round() as i64);
    let off_line = (-REACH..=REACH)
        .flat_map(|dy| (-REACH..=REACH).map(move |dx| (cx + dx, cy + dy)))
        .filter(|&(x, y)| x >= 0 && y >= 0 && x < i64::from(gray.width()) && y < i64::from(gray.height()))
        .filter(|&(x, y)| {
            let p = Point::new(x as f64 + 0.5, height - y as f64 - 0.5);
            line.line_distance(p) > 3.0 && gray.get_pixel(x as u32, y as u32).0[0] < 140
        })
        .count();
    off_line >= 4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_of_a_crossed_line_are_one_line() {
        let piece = |id, a: f64, b: f64, y| (EntityId(id), Segment::new(Point::new(a, y), Point::new(b, y)));
        let joined =
            chains(vec![piece(1, 0.0, 700.0, 10.0), piece(2, 712.0, 760.0, 10.5), piece(3, 0.0, 90.0, 60.0)]);
        assert_eq!(joined.len(), 2);
        assert_eq!(joined[0].pieces.len(), 2);
        assert!((joined[0].line.length() - 760.0).abs() < 1.0);
    }
}
