//! The accumulation buffer of the rasterizer: what each edge changes in the
//! coverage of a row, from one pixel to the next.
//!
//! Most of a shape's pixels are far from any edge. The buffer keeps track of
//! the blocks of cells that edges touch, so the others are filled with the
//! coverage at their start.

#[cfg(feature = "nostd")]
use alloc::{vec, vec::Vec};

/// The cells in a block.
const BLOCK: usize = 16;

/// The blocks that one word of [`Cells::touched`] stands for.
const WORD: usize = u64::BITS as usize;

pub(super) struct Cells {
    width: usize,
    height: usize,
    /// The cells of a row: whole blocks, with at least two cells right of the
    /// bitmap for the edges along its side.
    stride: usize,
    values: Vec<f32>,
    /// A bit for each block that holds something, in `words` per row.
    touched: Vec<u64>,
    words: usize,
}

impl Cells {
    /// The empty cells of a `width × height` bitmap.
    pub(super) fn new(width: usize, height: usize) -> Self {
        let blocks = (width + 2).div_ceil(BLOCK);
        let words = blocks.div_ceil(WORD);
        Self {
            width,
            height,
            stride: blocks * BLOCK,
            values: vec![0.0; blocks * BLOCK * height],
            touched: vec![0; words * height],
            words,
        }
    }

    /// The cell `first` of row `y` and the `others` after it, to be changed.
    pub(super) fn edge(&mut self, y: usize, first: usize, others: usize) -> &mut [f32] {
        let last = first + others;
        for block in first / BLOCK..=last / BLOCK {
            self.touched[y * self.words + block / WORD] |= 1 << (block % WORD);
        }
        let row = y * self.stride;
        &mut self.values[row + first..=row + last]
    }

    /// The `width * height` coverage bytes that the cells add up to, by the
    /// non-zero winding rule: `min(|sum|, 1)`.
    pub(super) fn coverage(&self) -> Vec<u8> {
        let mut coverage = vec![0; self.width * self.height];
        let rows = self.values.chunks_exact(self.stride);
        let touched = self.touched.chunks_exact(self.words);
        let out = coverage.chunks_exact_mut(self.width.max(1));
        for ((row, touched), out) in rows.zip(touched).zip(out) {
            let (mut sum, mut last) = (0.0, 0);
            let blocks = row.chunks_exact(BLOCK).zip(out.chunks_mut(BLOCK));
            for (k, (cells, out)) in blocks.enumerate() {
                if touched[k / WORD] >> (k % WORD) & 1 == 0 {
                    if last > 0 {
                        out.fill(last);
                    }
                    continue;
                }
                let mut sums = [0.0; BLOCK];
                for (to, cell) in sums.iter_mut().zip(cells) {
                    sum += cell;
                    *to = sum;
                }
                let bytes = to_bytes(&sums);
                out.copy_from_slice(&bytes[..out.len()]);
                last = bytes[BLOCK - 1];
            }
        }
        coverage
    }
}

/// The coverage `min(|sum|, 1)` of each sum, as a byte.
#[cfg(feature = "simd")]
fn to_bytes(sums: &[f32; BLOCK]) -> [u8; BLOCK] {
    use wide::{f32x8, i16x8, u8x16};
    let half = |start: usize| {
        let sums = f32x8::new(core::array::from_fn(|k| sums[start + k]));
        let scaled = sums.abs().fast_min(f32x8::splat(1.0)) * f32x8::splat(255.0);
        i16x8::from_i32x8_saturate((scaled + f32x8::splat(0.5)).fast_trunc_int())
    };
    u8x16::narrow_i16x8(half(0), half(BLOCK / 2)).to_array()
}

/// The coverage `min(|sum|, 1)` of each sum, as a byte.
#[cfg(not(feature = "simd"))]
fn to_bytes(sums: &[f32; BLOCK]) -> [u8; BLOCK] {
    sums.map(|sum| (sum.abs().min(1.0) * 255.0 + 0.5) as u8)
}
