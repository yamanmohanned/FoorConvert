//! Group glyph-sized marks into words and cut them out upright.

use image::{GrayImage, imageops};

/// A word-sized group of marks in image coordinates (y down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Word {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
    /// Written bottom to top, as vertical dimensions are.
    pub vertical: bool,
}

type Bounds = [f64; 4];

/// Merge boxes that follow each other along `axis` (0: left to right, 1: top to
/// bottom) with matching extent across it.
fn chain(mut boxes: Vec<Bounds>, axis: usize) -> Vec<(Bounds, usize)> {
    let across = 1 - axis;
    boxes.sort_by(|a, b| a[axis].total_cmp(&b[axis]));
    let mut groups: Vec<(Bounds, usize)> = Vec::new();
    for b in boxes {
        let size = b[across + 2] - b[across];
        let joined = groups.iter_mut().find(|(g, _)| {
            let group = g[across + 2] - g[across];
            let overlap = g[across + 2].min(b[across + 2]) - g[across].max(b[across]);
            let gap = b[axis] - g[axis + 2];
            overlap >= 0.5 * size.min(group)
                && gap <= 0.9 * group.max(size)
                && size.max(group) <= 2.2 * size.min(group)
        });
        match joined {
            Some((g, n)) => {
                *g = [g[0].min(b[0]), g[1].min(b[1]), g[2].max(b[2]), g[3].max(b[3])];
                *n += 1;
            }
            None => groups.push((b, 1)),
        }
    }
    groups
}

/// Words among `glyphs`, each given as `[min x, min y, max x, max y]`.
/// Horizontal words are preferred; marks left over are tried as vertical ones.
pub fn find_words(glyphs: &[Bounds], image: (u32, u32)) -> Vec<Word> {
    let letters: Vec<Bounds> = glyphs.iter().copied().filter(|b| (b[2] - b[0]).max(b[3] - b[1]) >= 5.0).collect();
    let word = |b: Bounds, vertical: bool| Word {
        x0: b[0].max(0.0) as u32,
        y0: b[1].max(0.0) as u32,
        x1: (b[2].ceil() as u32).min(image.0),
        y1: (b[3].ceil() as u32).min(image.1),
        vertical,
    };
    let mut words = Vec::new();
    let mut alone = Vec::new();
    for (b, n) in chain(letters.clone(), 0) {
        if n >= 2 && b[2] - b[0] >= b[3] - b[1] {
            words.push(word(b, false));
        } else {
            alone.extend(letters.iter().filter(|g| g[0] >= b[0] && g[2] <= b[2] && g[1] >= b[1] && g[3] <= b[3]));
        }
    }
    for (b, n) in chain(alone, 1) {
        if n >= 2 && b[3] - b[1] > b[2] - b[0] {
            words.push(word(b, true));
        }
    }
    words
}

impl Word {
    /// Height of the capitals, whichever way the word runs.
    pub fn size(&self) -> u32 {
        if self.vertical { self.x1 - self.x0 } else { self.y1 - self.y0 }
    }

    /// The word cut out of `page` with a little paper around it, upright.
    pub fn crop(&self, page: &GrayImage) -> GrayImage {
        let margin = (self.size() / 5).max(2);
        let x = self.x0.saturating_sub(margin);
        let y = self.y0.saturating_sub(margin);
        let w = (self.x1 + margin).min(page.width()) - x;
        let h = (self.y1 + margin).min(page.height()) - y;
        let cut = imageops::crop_imm(page, x, y, w, h).to_image();
        if self.vertical { imageops::rotate90(&cut) } else { cut }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_in_a_row_and_in_a_column_become_words() {
        let row = (0..4).map(|i| [10.0 + 9.0 * f64::from(i), 10.0, 17.0 + 9.0 * f64::from(i), 22.0]);
        let column = (0..3).map(|i| [100.0, 40.0 + 9.0 * f64::from(i), 112.0, 47.0 + 9.0 * f64::from(i)]);
        let stray = [[200.0, 200.0, 206.0, 210.0]];
        let glyphs: Vec<_> = row.chain(column).chain(stray).collect();
        let words = find_words(&glyphs, (300, 300));
        assert_eq!(words.len(), 2);
        assert_eq!(words[0], Word { x0: 10, y0: 10, x1: 44, y1: 22, vertical: false });
        assert!(words[1].vertical);
    }
}
