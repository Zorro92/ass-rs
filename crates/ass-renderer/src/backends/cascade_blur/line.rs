//! A row of samples, and the steps of a blur that work across.

use bytemuck::cast_slice;
use wide::u16x8;

use super::pass::{doubled, halved};
use super::resize::{double_across, halve_across};
use super::samples::{blocks, LANES};

/// Blocks of zeros on each side of a line, enough for every step that works
/// across.
const PAD: usize = 4;

/// How many samples are before a line.
pub(super) const EDGE: usize = PAD * LANES;

/// A row of samples with zeros around it.
#[derive(Default)]
pub(super) struct Line {
    current: Vec<u16x8>,
    /// The memory for the next step's row.
    next: Vec<u16x8>,
    /// The memory for the even and the odd samples of a row.
    halves: [Vec<u16>; 2],
    width: usize,
}

impl Line {
    /// Make room for rows of up to this `width`.
    pub(super) fn start(&mut self, width: usize) {
        for line in [&mut self.current, &mut self.next] {
            line.clear();
            line.resize(blocks(width) + 2 * PAD, u16x8::ZERO);
        }
        for half in &mut self.halves {
            half.resize(self.current.len() * LANES / 2, 0);
        }
    }

    /// Go on with the row of this `width` that `draw` makes.
    pub(super) fn draw(&mut self, width: usize, draw: impl FnOnce(&mut [u16x8])) {
        self.step(width, |_, _, out| draw(out));
    }

    /// Halve the row.
    pub(super) fn halve(&mut self) {
        self.step(halved(self.width), halve_across);
    }

    /// Double the row.
    pub(super) fn double(&mut self) {
        self.step(doubled(self.width), |line, _, out| double_across(line, out));
    }

    /// Go on with the row of this `width` that `draw` makes of the current
    /// [`Self::samples`]. It may use the second argument as well.
    fn step(&mut self, width: usize, draw: impl FnOnce(&[u16], &mut [Vec<u16>; 2], &mut [u16x8])) {
        let end = PAD + blocks(width);
        draw(
            cast_slice(&self.current),
            &mut self.halves,
            &mut self.next[PAD..end],
        );
        self.next[end..end + PAD].fill(u16x8::ZERO);
        core::mem::swap(&mut self.current, &mut self.next);
        self.width = width;
    }

    /// The samples from [`EDGE`] before the row on, and zeros after it.
    pub(super) fn samples(&self) -> &[u16] {
        cast_slice(&self.current)
    }

    /// The blocks of the row.
    pub(super) fn row(&self) -> &[u16x8] {
        &self.current[PAD..PAD + blocks(self.width)]
    }

    /// The bytes that the memory takes.
    pub(super) fn kept_bytes(&self) -> usize {
        let blocks = self.current.capacity() + self.next.capacity();
        let samples: usize = self.halves.iter().map(Vec::capacity).sum();
        blocks * size_of::<u16x8>() + samples * size_of::<u16>()
    }
}

#[cfg(test)]
mod tests {
    use super::{u16x8, Line};

    #[test]
    fn all_rows_count_as_memory() {
        let line = Line {
            current: Vec::with_capacity(3),
            next: Vec::with_capacity(50),
            halves: [700, 9000].map(Vec::with_capacity),
            width: 0,
        };
        let expected = 53 * size_of::<u16x8>() + 9700 * size_of::<u16>();
        assert_eq!(line.kept_bytes(), expected);
    }
}
