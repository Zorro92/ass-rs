//! Subpixel shifts of a coverage tile.

#[cfg(feature = "nostd")]
use alloc::vec;

use crate::backends::lanes::{Lanes, Work};

use super::CoverageTile;

/// Move coverage from each pixel to its right neighbour, then down one row.
pub(super) struct Shift<'a> {
    pub(super) tile: &'a CoverageTile,
    pub(super) data: &'a mut [u8],
    pub(super) row_size: usize,
    pub(super) part: (u8, u8),
}

/// The share handed to the next pixel.
#[inline(always)]
fn share(coverage: u8, part: u8) -> u8 {
    ((u16::from(coverage) * u16::from(part)) >> 6) as u8
}

impl Work for Shift<'_> {
    type Output = ();

    #[inline(always)]
    fn run<L: Lanes>(self, _: L) {
        let Self {
            tile,
            data,
            row_size,
            part: (right, down),
        } = self;
        let rows = tile.data.chunks_exact((tile.width as usize).max(1));
        for (from, to) in rows.zip(data.chunks_exact_mut(row_size)) {
            to[0] = from[0] - share(from[0], right);
            for ((moved, &pixel), &before) in to[1..].iter_mut().zip(&from[1..]).zip(from) {
                *moved = pixel - share(pixel, right) + share(before, right);
            }
            let kept = share(from[from.len() - 1], right);
            to[row_size - 1] = to[row_size - 1].saturating_add(kept);
        }
        let mut handed = vec![0u8; row_size];
        for row in data.chunks_exact_mut(row_size) {
            for (coverage, handed) in row.iter_mut().zip(&mut handed) {
                let next = share(*coverage, down);
                *coverage = *coverage - next + *handed;
                *handed = next;
            }
        }
        if let Some(last) = data.chunks_exact_mut(row_size).last() {
            for (coverage, kept) in last.iter_mut().zip(handed) {
                *coverage = coverage.saturating_add(kept);
            }
        }
    }
}
