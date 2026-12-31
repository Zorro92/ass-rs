//! The cascade blur's 16-bit main filter, ported from libass's
//! `c/blur_template.h` (ISC licence, notice in `mod.rs`). Pixels hold coverage
//! scaled to `0..=0x4000`; everything outside a plane reads as zero. libass
//! stores the planes as vertical stripes for SIMD; these work on rows and give
//! the same values.

use wide::{i16x8, i32x4, i32x8, u16x8};

use super::plane::{signed, Planes, LANES, PAD};

/// The middle of the range of two pixels' sum.
const MIDDLE: i16x8 = i16x8::new([0x4000; LANES]);

/// The main filter. Its weights are for pairs of pixels at the same distance
/// before and after the centre, from the nearest pair on.
struct Filter {
    /// Two weights each, over and over.
    weights: [i16x8; 4],
    /// The sum of the weights.
    sum: i16x8,
}

/// Sums of products for the pixels of a block.
struct Sums([i32x4; 2]);

impl Sums {
    /// Add `a` and `b` times the first and the second of two `weights`.
    #[inline(always)]
    fn add(&mut self, a: i16x8, b: i16x8, weights: i16x8) {
        let [a0, a1, a2, a3, a4, a5, a6, a7] = a.to_array();
        let [b0, b1, b2, b3, b4, b5, b6, b7] = b.to_array();
        self.0[0] += i16x8::new([a0, b0, a1, b1, a2, b2, a3, b3]).dot(weights);
        self.0[1] += i16x8::new([a4, b4, a5, b5, a6, b6, a7, b7]).dot(weights);
    }

    /// The upper halves of the sums.
    #[inline(always)]
    fn upper(self) -> i16x8 {
        let [[a, b, c, d], [e, f, g, h]] = self.0.map(|sums| (sums >> 16_i32).to_array());
        i16x8::from_i32x8_saturate(i32x8::new([a, b, c, d, e, f, g, h]))
    }
}

/// The first samples of a line.
#[inline(always)]
fn load(line: &[u16]) -> i16x8 {
    let line = &line[..LANES];
    i16x8::new(core::array::from_fn(|k| line[k] as i16))
}

impl Filter {
    fn new(weights: &[i16]) -> Self {
        let weight = |n: usize| weights.get(n).copied().unwrap_or(0);
        let two = |n: usize| core::array::from_fn(|k| weight(2 * n + k % 2));
        Self {
            weights: core::array::from_fn(|n| i16x8::new(two(n))),
            sum: i16x8::splat(weights.iter().sum()),
        }
    }

    /// The pixels in the middle of the `2 * N + 1` that `line` gives, plus the
    /// weights times the differences of their `N` pairs from them, rounded
    /// like libass.
    ///
    /// The differences are taken from [`MIDDLE`], and that of the centre is
    /// weighted once with the sum. This adds up to the same, and the factors
    /// fit 16 bits, so that two products are made and added in one step.
    #[inline(always)]
    fn apply<const N: usize>(&self, line: impl Fn(usize) -> i16x8) -> u16x8 {
        let center = line(N);
        let mut sums = Sums([i32x4::splat(0x8000); 2]);
        sums.add(MIDDLE - center, i16x8::ZERO - center, self.sum);
        let factors = |n: usize| {
            if n < N {
                line(N - 1 - n) + line(N + 1 + n) - MIDDLE
            } else {
                i16x8::ZERO
            }
        };
        for (pair, &weights) in self.weights.iter().enumerate().take(N.div_ceil(2)) {
            sums.add(factors(2 * pair), factors(2 * pair + 1), weights);
        }
        let filtered = center + sums.upper();
        u16x8::new(filtered.to_array().map(|sample| sample as u16))
    }
}

fn horz<const N: usize>(planes: &mut Planes, filter: &Filter) {
    planes.across(planes.current.width + 2 * N, |row, out| {
        let starts = (PAD - 2 * N..).step_by(LANES);
        for (out, start) in out.iter_mut().zip(starts) {
            let row = &row[start..start + LANES + 2 * N];
            *out = filter.apply::<N>(|k| load(&row[k..]));
        }
    });
}

/// Filter columns of blocks, each in a row of its own.
fn vert<const N: usize>(planes: &mut Planes, filter: &Filter) {
    let (width, height) = (planes.current.width, planes.current.height);
    let blocks = width.div_ceil(LANES);
    let mut column = vec![i16x8::ZERO; height + 4 * N];
    planes.down(height + 2 * N, |src, out| {
        for at in 0..blocks {
            for (block, row) in column[2 * N..].iter_mut().zip(src.all_rows()) {
                *block = signed(row[at]);
            }
            let rows = out.chunks_exact_mut(blocks);
            for (blocks, row) in column.windows(2 * N + 1).zip(rows) {
                row[at] = filter.apply::<N>(|k| blocks[k]);
            }
        }
    });
}

/// Blur across with the `weights` of 4 to 8 taps on each side.
pub(super) fn blur_horz(planes: &mut Planes, weights: &[i16]) {
    let filter = Filter::new(weights);
    match weights.len() {
        4 => horz::<4>(planes, &filter),
        5 => horz::<5>(planes, &filter),
        6 => horz::<6>(planes, &filter),
        7 => horz::<7>(planes, &filter),
        _ => horz::<8>(planes, &filter),
    }
}

/// Blur down with the `weights` of 4 to 8 taps on each side.
pub(super) fn blur_vert(planes: &mut Planes, weights: &[i16]) {
    let filter = Filter::new(weights);
    match weights.len() {
        4 => vert::<4>(planes, &filter),
        5 => vert::<5>(planes, &filter),
        6 => vert::<6>(planes, &filter),
        7 => vert::<7>(planes, &filter),
        _ => vert::<8>(planes, &filter),
    }
}
