//! A row of samples, and the steps of a blur that work across.

use bytemuck::cast_slice;

use super::pass::{doubled, halved};
use super::resize::{double_across, halve_across};
use super::samples::blocks;
use crate::backends::lanes::{Block, Lanes, BLOCK};

/// Blocks of zeros on each side of a line, enough for every step that works
/// across.
const PAD: usize = 2;

/// How many samples are before a line.
pub(super) const EDGE: usize = PAD * BLOCK;

/// A row of samples with zeros around it.
#[derive(Default)]
pub(super) struct Line {
    current: Vec<Block>,
    /// The memory for the next step's row.
    next: Vec<Block>,
    /// The memory for the even and the odd samples of a row.
    halves: [Vec<u16>; 2],
    width: usize,
}

impl Line {
    /// Make room for rows of up to this `width`.
    pub(super) fn start(&mut self, width: usize) {
        for line in [&mut self.current, &mut self.next] {
            line.clear();
            line.resize(blocks(width) + 2 * PAD, Block::ZERO);
        }
        for half in &mut self.halves {
            half.resize(self.current.len() * BLOCK / 2, 0);
        }
    }

    /// Go on with the row of this `width` that `draw` makes.
    pub(super) fn draw(&mut self, width: usize, draw: impl FnOnce(&mut [Block])) {
        self.step(width, |_, _, out| draw(out));
    }

    /// Halve the row.
    pub(super) fn halve(&mut self, lanes: impl Lanes) {
        self.step(halved(self.width), |line, halves, out| {
            lanes.call(
                #[inline(always)]
                || halve_across(lanes, line, halves, out),
            );
        });
    }

    /// Double the row.
    pub(super) fn double(&mut self, lanes: impl Lanes) {
        self.step(doubled(self.width), |line, _, out| {
            lanes.call(
                #[inline(always)]
                || double_across(lanes, line, out),
            );
        });
    }

    /// Go on with the row of this `width` that `draw` makes of the current
    /// [`Self::samples`]. It may use the second argument as well.
    fn step(&mut self, width: usize, draw: impl FnOnce(&[u16], &mut [Vec<u16>; 2], &mut [Block])) {
        let end = PAD + blocks(width);
        draw(
            cast_slice(&self.current),
            &mut self.halves,
            &mut self.next[PAD..end],
        );
        self.next[end..end + PAD].fill(Block::ZERO);
        core::mem::swap(&mut self.current, &mut self.next);
        self.width = width;
    }

    /// The samples from [`EDGE`] before the row on, and zeros after it.
    pub(super) fn samples(&self) -> &[u16] {
        cast_slice(&self.current)
    }

    /// The blocks of the row.
    pub(super) fn row(&self) -> &[Block] {
        &self.current[PAD..PAD + blocks(self.width)]
    }

    /// The bytes that the memory takes.
    pub(super) fn kept_bytes(&self) -> usize {
        let blocks = self.current.capacity() + self.next.capacity();
        let samples: usize = self.halves.iter().map(Vec::capacity).sum();
        blocks * size_of::<Block>() + samples * size_of::<u16>()
    }
}

#[cfg(test)]
mod tests {
    use super::{Block, Line};

    #[test]
    fn all_rows_count_as_memory() {
        let line = Line {
            current: Vec::with_capacity(3),
            next: Vec::with_capacity(50),
            halves: [700, 9000].map(Vec::with_capacity),
            width: 0,
        };
        let expected = 53 * size_of::<Block>() + 9700 * size_of::<u16>();
        assert_eq!(line.kept_bytes(), expected);
    }
}
