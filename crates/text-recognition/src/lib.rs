//! Reads printed text in raster drawings, locally, with a small recognition
//! model (PaddleOCR PP-OCRv4, Apache-2.0; see `assets/models`).
//!
//! What it reads is a suggestion. Nothing is calibrated from it until the user
//! confirms a value.

mod words;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use image::{GrayImage, imageops};
use tract_onnx::prelude::*;

pub use words::{Word, find_words};

/// Recorded in documents that used the model.
pub const MODEL_ID: &str =
    "PP-OCRv4 mobile recognition, sha256 48fc40f24f6d2a207a2b1091d3437eb3cc3eb6b676dc3ef9c37384005483683b";

const MODEL: &[u8] = include_bytes!("../../../assets/models/ppocr-v4-rec/model.onnx");
const KEYS: &str = include_str!("../../../assets/models/ppocr-v4-rec/keys.txt");
const HEIGHT: u32 = 48;
/// The model is prepared once per input width.
const WIDTHS: [u32; 4] = [96, 192, 384, 768];

type Plan = Arc<TypedRunnableModel<TypedModel>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub text: String,
    /// Mean probability of the characters read. It ranks readings; it is not a
    /// probability that the text is right.
    pub confidence: f32,
}

#[derive(Default)]
pub struct Recognizer {
    plans: [OnceLock<Option<Plan>>; WIDTHS.len()],
}

/// The process-wide recognizer. Models are prepared on first use.
pub fn recognizer() -> &'static Recognizer {
    static SHARED: OnceLock<Recognizer> = OnceLock::new();
    SHARED.get_or_init(Recognizer::default)
}

fn prepare(width: u32) -> TractResult<Plan> {
    let shape = [1, 3, HEIGHT as usize, width as usize];
    let model = tract_onnx::onnx()
        .model_for_read(&mut &MODEL[..])?
        .with_input_fact(0, f32::fact(shape).into())?
        .into_optimized()?
        .into_runnable()?;
    Ok(Arc::new(model))
}

impl Recognizer {
    /// Read several crops, spread over the processor's cores. The results are
    /// in the order of the crops and the same as reading them one by one.
    pub fn read_all(&self, crops: &[GrayImage]) -> Vec<Option<Reading>> {
        let next = AtomicUsize::new(0);
        let mut readings: Vec<Option<Reading>> = vec![None; crops.len()];
        let worker = || {
            std::iter::from_fn(|| {
                let i = next.fetch_add(1, Ordering::Relaxed);
                crops.get(i).map(|crop| (i, self.read(crop)))
            })
            .collect::<Vec<_>>()
        };
        std::thread::scope(|scope| {
            let extra: Vec<_> = (1..threads().min(crops.len())).map(|_| scope.spawn(worker)).collect();
            let mut done = worker();
            for thread in extra {
                done.extend(thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
            }
            done.into_iter().for_each(|(i, reading)| readings[i] = reading);
        });
        readings
    }

    /// Read one line of text from an upright crop (dark text on light paper).
    /// Returns `None` when nothing legible is found.
    pub fn read(&self, crop: &GrayImage) -> Option<Reading> {
        let (w, h) = crop.dimensions();
        if w < 3 || h < 5 {
            return None;
        }
        let scaled = (w * HEIGHT).div_ceil(h).clamp(HEIGHT / 2, WIDTHS[WIDTHS.len() - 1]);
        let index = WIDTHS.iter().position(|&limit| scaled <= limit)?;
        let width = WIDTHS[index];
        let plan = self.plans[index].get_or_init(|| prepare(width).ok()).as_ref()?;
        let line = imageops::resize(crop, scaled, HEIGHT, imageops::FilterType::Triangle);
        // Padding is zero after normalisation, which is mid grey.
        let input: Tensor =
            tract_ndarray::Array4::<f32>::from_shape_fn((1, 3, HEIGHT as usize, width as usize), |(_, _, y, x)| {
                if (x as u32) < scaled {
                    (f32::from(line.get_pixel(x as u32, y as u32).0[0]) / 255.0 - 0.5) / 0.5
                } else {
                    0.0
                }
            })
            .into();
        let output = plan.run(tvec!(input.into())).ok()?;
        let scores = output[0].to_array_view::<f32>().ok()?;
        let shape = scores.shape().to_vec();
        let &[1, steps, classes] = shape.as_slice() else { return None };
        let data = scores.as_slice()?;
        decode(data.chunks_exact(classes).take(steps))
    }
}

/// Threads worth using for reading.
pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

/// Greedy CTC decoding: class 0 is blank, repeats collapse, and the class after
/// the last dictionary entry is a space.
fn decode<'a>(steps: impl Iterator<Item = &'a [f32]>) -> Option<Reading> {
    let keys: Vec<&str> = KEYS.lines().collect();
    let (mut text, mut sum, mut count, mut previous) = (String::new(), 0.0, 0u32, 0);
    for step in steps {
        let (best, &score) = step.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
        if best != 0 && best != previous {
            text.push_str(keys.get(best - 1).copied().unwrap_or(" "));
            sum += score;
            count += 1;
        }
        previous = best;
    }
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(Reading { confidence: sum / count as f32, text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_model_is_the_recorded_one() {
        use sha2::Digest;
        let digest: String = sha2::Sha256::digest(MODEL).iter().map(|b| format!("{b:02x}")).collect();
        assert!(MODEL_ID.ends_with(&digest), "{digest}");
    }

    #[test]
    fn decoding_collapses_repeats_and_drops_blanks() {
        let classes = KEYS.lines().count() + 2;
        let step = |c: usize| {
            let mut v = vec![0.0f32; classes];
            v[c] = 0.9;
            v
        };
        let key = |ch: &str| KEYS.lines().position(|k| k == ch).expect("in dictionary") + 1;
        let frames = [key("1"), key("1"), 0, key("1"), classes - 1, key("m"), 0].map(step);
        let reading = decode(frames.iter().map(Vec::as_slice)).expect("text");
        assert_eq!(reading.text, "11 m");
        assert!((reading.confidence - 0.9).abs() < 1e-6);
    }
}
