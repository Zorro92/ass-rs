//! The cascade blur's 16-bit main filter, ported from libass's
//! `c/blur_template.h` (ISC licence, notice in `mod.rs`). Pixels hold coverage
//! scaled to `0..=0x4000`; everything outside a plane reads as zero. libass
//! stores the planes as vertical stripes for SIMD; these work on rows and give
//! the same values.

use core::slice::from_ref;

use bytemuck::cast;

use super::line::EDGE;
use super::window::Window;
use crate::backends::lanes::{words, words_mut, Block, Lanes, BLOCK};

/// The middle of the range of two pixels' sum.
const MIDDLE: i16 = 0x4000;

/// The main filter. Its weights are for pairs of pixels at the same distance
/// before and after the centre, from the nearest pair on, and then for the
/// centre.
#[derive(Clone)]
struct Filter {
    /// Two weights each, over and over.
    weights: [Block; 5],
    /// What the sums start with.
    start: i32,
}

/// A [`Filter`] in registers, with `N` taps on each side.
struct Taps<L: Lanes, const N: usize> {
    lanes: L,
    weights: [L::Words; 5],
    start: L::Sums,
}

impl<L: Lanes, const N: usize> Taps<L, N> {
    /// The pixels in the middle of the `2 * N + 1` that `line` gives, rounded
    /// like libass. The centre takes the place of a pair after the `N` pairs, and
    /// of two if that makes their number even.
    ///
    /// The steps are written out because a loop here is not always unrolled.
    #[inline(always)]
    fn apply(&self, line: impl Fn(usize) -> L::Words) -> L::Words {
        let (mut sums, center) = (self.start, line(N));
        sums = self.add_factors::<0>(sums, &line, center);
        sums = self.add_factors::<1>(sums, &line, center);
        sums = self.add_factors::<2>(sums, &line, center);
        sums = self.add_factors::<3>(sums, &line, center);
        sums = self.add_factors::<4>(sums, &line, center);
        self.lanes.upper_halves(sums)
    }

    /// Add two factors times the weights `AT`, if the filter has as many. A factor
    /// is a pair of the pixels that `line` gives, or the one in their `center`
    /// after all pairs, which has both weights if it is the first of two.
    #[inline(always)]
    fn add_factors<const AT: usize>(
        &self,
        sums: L::Sums,
        line: &impl Fn(usize) -> L::Words,
        center: L::Words,
    ) -> L::Sums {
        if AT > N / 2 {
            return sums;
        }
        let Self { lanes, weights, .. } = self;
        if 2 * AT == N {
            return lanes.add_product(sums, center, weights[AT]);
        }
        let factors = [2 * AT, 2 * AT + 1].map(
            #[inline(always)]
            |n| {
                if n >= N {
                    return center;
                }
                let sum = lanes.add(line(N - 1 - n), line(N + 1 + n));
                lanes.sub(sum, lanes.splat(MIDDLE))
            },
        );
        lanes.add_products(sums, factors, weights[AT])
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
        let two = |n: usize| [[weight(2 * n), weight(2 * n + 1)]; BLOCK / 2];
        Self {
            weights: core::array::from_fn(|n| cast(two(n))),
            start: 0x8000 + sum * i32::from(MIDDLE),
        }
    }

    /// The filter in registers, which spares a loop from reading it again.
    #[inline(always)]
    fn taps<L: Lanes, const N: usize>(&self, lanes: L) -> Taps<L, N> {
        Taps {
            lanes,
            weights: core::array::from_fn(
                #[inline(always)]
                |n| words::<L>(from_ref(&self.weights[n]))[0],
            ),
            start: lanes.sums(self.start),
        }
    }

    #[inline(always)]
    fn across<L: Lanes, const N: usize>(&self, lanes: L, line: &[u16], out: &mut [Block]) {
        let taps = self.taps::<L, N>(lanes);
        let mut start = EDGE - 2 * N;
        for out in words_mut::<L>(out) {
            let line = &line[start..start + L::COUNT + 2 * N];
            start += L::COUNT;
            *out = taps.apply(
                #[inline(always)]
                |k| lanes.load(&line[k..]),
            );
        }
    }

    /// Blur down, with `N` taps on each side: two rows of the last `2 * N + 2`.
    #[inline(always)]
    fn down<L: Lanes, const N: usize>(
        &self,
        lanes: L,
        rows: &Window,
        [upper, lower]: [&mut [Block]; 2],
    ) {
        let taps = self.taps::<L, N>(lanes);
        let blocks = upper.len();
        let mut rows = rows.rows();
        let before = rows.take::<N>().map(|row| words::<L>(&row[..blocks]));
        let centers = rows.take::<2>().map(|row| words::<L>(&row[..blocks]));
        let after = rows.take::<N>().map(|row| words::<L>(&row[..blocks]));
        for (at, out) in words_mut::<L>(upper).iter_mut().enumerate() {
            *out = taps.apply(
                #[inline(always)]
                |k| match k.checked_sub(N) {
                    None => before[k][at],
                    Some(0) => centers[0][at],
                    Some(1) => centers[1][at],
                    Some(k) => after[k - 2][at],
                },
            );
        }
        for (at, out) in words_mut::<L>(&mut lower[..blocks]).iter_mut().enumerate() {
            *out = taps.apply(
                #[inline(always)]
                |k| match (k + 1).checked_sub(N) {
                    None => before[k + 1][at],
                    Some(0) => centers[0][at],
                    Some(1) => centers[1][at],
                    Some(k) => after[k - 2][at],
                },
            );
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
    #[inline(always)]
    pub(super) fn across<L: Lanes>(&self, lanes: L, line: &[u16], out: &mut [Block]) {
        match self.radius {
            4 => self.filter.across::<L, 4>(lanes, line, out),
            5 => self.filter.across::<L, 5>(lanes, line, out),
            6 => self.filter.across::<L, 6>(lanes, line, out),
            7 => self.filter.across::<L, 7>(lanes, line, out),
            _ => self.filter.across::<L, 8>(lanes, line, out),
        }
    }

    /// Blur down: two rows of the last ones of a picture, which are two more than
    /// the taps on both sides.
    #[inline(always)]
    pub(super) fn down<L: Lanes>(&self, lanes: L, rows: &Window, pair: [&mut [Block]; 2]) {
        match self.radius {
            4 => self.filter.down::<L, 4>(lanes, rows, pair),
            5 => self.filter.down::<L, 5>(lanes, rows, pair),
            6 => self.filter.down::<L, 6>(lanes, rows, pair),
            7 => self.filter.down::<L, 7>(lanes, rows, pair),
            _ => self.filter.down::<L, 8>(lanes, rows, pair),
        }
    }
}
