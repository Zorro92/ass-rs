//! The cascade blur's 16-bit main filter, ported from libass's
//! `c/blur_template.h` (ISC licence, notice in `mod.rs`). Pixels hold coverage
//! scaled to `0..=0x4000`; everything outside a plane reads as zero. libass
//! stores the planes as vertical stripes for SIMD; these work on rows and give
//! the same values.

use wide::{i16x8, i32x4, i32x8, u16x8};

use super::line::EDGE;
use super::samples::{load, signed, LANES};
use super::window::Window;

/// The middle of the range of two pixels' sum.
const MIDDLE: i16x8 = i16x8::new([0x4000; LANES]);

/// The main filter. Its weights are for pairs of pixels at the same distance
/// before and after the centre, from the nearest pair on, and then for the
/// centre.
#[derive(Clone)]
struct Filter {
    /// Two weights each, over and over.
    weights: [i16x8; 5],
    /// What the sums start with.
    start: i32,
}

/// Sums of products for the pixels of a block.
struct Sums([i32x4; 2]);

impl Sums {
    /// Add `a` and `b` times the first and the second of two `weights`, the way
    /// that takes the fewest instructions.
    #[inline(always)]
    fn add(&mut self, a: i16x8, b: i16x8, weights: i16x8) {
        if cfg!(target_arch = "aarch64") {
            self.add_each(a, b, weights);
        } else {
            self.add_pairs(a, b, weights);
        }
    }

    /// Multiply and add one factor at a time, which is one instruction of ARM.
    #[inline(always)]
    fn add_each(&mut self, a: i16x8, b: i16x8, weights: i16x8) {
        let [first, second, ..] = weights.to_array();
        for (factors, weight) in [(a, first), (b, second)] {
            let products = factors.mul_widen(i16x8::splat(weight)).to_array();
            let [a, b, c, d, e, f, g, h] = products;
            self.0[0] += i32x4::new([a, b, c, d]);
            self.0[1] += i32x4::new([e, f, g, h]);
        }
    }

    /// Multiply both factors and add the products in one instruction of x86.
    #[inline(always)]
    fn add_pairs(&mut self, a: i16x8, b: i16x8, weights: i16x8) {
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

impl Filter {
    /// The filter for these weights of pairs.
    ///
    /// The factors of the pairs are their differences from [`MIDDLE`], to fit 16
    /// bits. The sums start with what that leaves out, and a half for rounding.
    fn new(pairs: &[i16]) -> Self {
        let sum: i32 = pairs.iter().copied().map(i32::from).sum();
        let center = 0x1_0000 - 2 * sum;
        let is_split = pairs.len() % 2 == 0;
        let centers = if is_split {
            [center / 2, center - center / 2]
        } else {
            [center, 0]
        };
        let centers = centers.map(|weight| i16::try_from(weight).unwrap_or(i16::MAX));
        let weight = |n: usize| {
            let center = || centers.get(n - pairs.len()).copied();
            pairs.get(n).copied().or_else(center).unwrap_or(0)
        };
        let two = |n: usize| core::array::from_fn(|k| weight(2 * n + k % 2));
        Self {
            weights: core::array::from_fn(|n| i16x8::new(two(n))),
            start: 0x8000 + sum * 0x4000,
        }
    }

    /// The pixels in the middle of the `2 * N + 1` that `line` gives, rounded
    /// like libass. The centre takes the place of a pair after the `N` pairs, and
    /// of two if that makes their number even.
    #[inline(always)]
    fn apply<const N: usize>(&self, line: impl Fn(usize) -> i16x8) -> u16x8 {
        let center = line(N);
        let mut sums = Sums([i32x4::splat(self.start); 2]);
        let factors = |n: usize| {
            if n < N {
                line(N - 1 - n) + line(N + 1 + n) - MIDDLE
            } else {
                center
            }
        };
        for (pair, &weights) in self.weights.iter().enumerate().take(N / 2 + 1) {
            sums.add(factors(2 * pair), factors(2 * pair + 1), weights);
        }
        u16x8::new(sums.upper().to_array().map(|sample| sample as u16))
    }

    fn across<const N: usize>(&self, line: &[u16], out: &mut [u16x8]) {
        let starts = (EDGE - 2 * N..).step_by(LANES);
        for (out, start) in out.iter_mut().zip(starts) {
            let line = &line[start..start + LANES + 2 * N];
            *out = self.apply::<N>(|k| signed(load(&line[k..])));
        }
    }

    /// Blur down, with `N` taps on each side: two rows of the last `2 * N + 2`.
    fn down<const N: usize>(&self, rows: &Window, [upper, lower]: [&mut [u16x8]; 2]) {
        let blocks = upper.len();
        let mut rows = rows.rows();
        let before = rows.take::<N>().map(|row| &row[..blocks]);
        let centers = rows.take::<2>().map(|row| &row[..blocks]);
        let after = rows.take::<N>().map(|row| &row[..blocks]);
        let block = |k: usize, at: usize| {
            signed(match k.checked_sub(N) {
                None => before[k][at],
                Some(k @ 0..2) => centers[k][at],
                Some(k) => after[k - 2][at],
            })
        };
        for (at, out) in upper.iter_mut().enumerate() {
            *out = self.apply::<N>(|k| block(k, at));
        }
        for (at, out) in lower[..blocks].iter_mut().enumerate() {
            *out = self.apply::<N>(|k| block(k + 1, at));
        }
    }
}

/// The main filter of a blur in one direction.
#[derive(Clone)]
pub(super) struct Blur {
    /// How many taps it has on each side, 4 to 8.
    radius: usize,
    filter: Filter,
}

impl Blur {
    /// The filter with these weights, from the nearest taps on.
    pub(super) fn new(weights: &[i16]) -> Self {
        Self {
            radius: weights.len(),
            filter: Filter::new(weights),
        }
    }

    /// How many taps the filter has on each side.
    pub(super) const fn radius(&self) -> usize {
        self.radius
    }

    /// Blur a `line` that starts at [`EDGE`].
    pub(super) fn across(&self, line: &[u16], out: &mut [u16x8]) {
        match self.radius {
            4 => self.filter.across::<4>(line, out),
            5 => self.filter.across::<5>(line, out),
            6 => self.filter.across::<6>(line, out),
            7 => self.filter.across::<7>(line, out),
            _ => self.filter.across::<8>(line, out),
        }
    }

    /// Blur down: two rows of the last ones of a picture, which are two more than
    /// the taps on both sides.
    pub(super) fn down(&self, rows: &Window, pair: [&mut [u16x8]; 2]) {
        match self.radius {
            4 => self.filter.down::<4>(rows, pair),
            5 => self.filter.down::<5>(rows, pair),
            6 => self.filter.down::<6>(rows, pair),
            7 => self.filter.down::<7>(rows, pair),
            _ => self.filter.down::<8>(rows, pair),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{i16x8, i32x4, Sums};

    #[test]
    fn both_ways_to_add_products_are_the_same() {
        let factors = [i16::MIN, -0x4000, -1, 0, 1, 77, 0x4000, i16::MAX].map(i16x8::splat);
        let a = i16x8::new([i16::MIN, -0x4000, -300, -1, 0, 1, 12_345, i16::MAX]);
        for b in factors {
            for weights in [[0, 0], [1, -1], [9000, -1234], [i16::MAX, 3]] {
                let [first, second] = weights;
                let weights = [first, second, first, second, first, second, first, second];
                let sums = [Sums::add_each, Sums::add_pairs].map(|add| {
                    let mut sums = Sums([i32x4::splat(0x8000); 2]);
                    add(&mut sums, a, b, i16x8::new(weights));
                    sums.0.map(i32x4::to_array)
                });
                assert_eq!(sums[0], sums[1], "{b:?} {weights:?}");
            }
        }
    }
}
