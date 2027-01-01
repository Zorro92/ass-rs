//! The cascade blur's halving and doubling filters, ported from libass's
//! `c/blur_template.h` (ISC licence, notice in `mod.rs`). Each halves or
//! doubles a picture in one direction with libass's exact rounding.

use super::line::EDGE;
use crate::backends::lanes::{words, words_mut, Block, Lanes};

/// The numbers with all bits flipped.
#[inline(always)]
fn flipped<L: Lanes>(lanes: L, samples: L::Words) -> L::Words {
    lanes.sub(lanes.splat(-1), samples)
}

/// libass `shrink_func`: kernel `[1, 5, 10, 10, 5, 1] / 32` with its exact
/// rounding. Samples are `0..=0x4000`, so two of them add up to 16 bits.
///
/// It takes means that are rounded down. They are those of the flipped samples,
/// rounded up and flipped.
#[inline(always)]
fn shrink<L: Lanes>(lanes: L, [p1p, p1n, z0p, z0n, n1p, n1n]: [L::Words; 6]) -> L::Words {
    let middle = flipped(lanes, lanes.add(z0p, z0n));
    let before = flipped(lanes, lanes.add(p1p, p1n));
    let after = flipped(lanes, lanes.add(n1p, n1n));
    let r = lanes.mean_up(lanes.mean_up(before, after), middle);
    let r = lanes.mean_up(r, flipped(lanes, lanes.add(p1n, n1p)));
    let r = flipped(lanes, lanes.mean_up(r, middle));
    lanes.shift_right::<1>(lanes.add(r, lanes.splat(1)))
}

/// Half the sum of `a` and `b`, rounded down.
#[inline(always)]
fn half_sum<L: Lanes>(lanes: L, a: L::Words, b: L::Words) -> L::Words {
    lanes.shift_right::<1>(lanes.add(a, b))
}

/// libass `expand_func`: kernels `[5, 10, 1] / 16` and `[1, 10, 5] / 16`.
#[inline(always)]
fn expand<L: Lanes>(lanes: L, [p1, z0, n1]: [L::Words; 3]) -> [L::Words; 2] {
    let r = half_sum(lanes, half_sum(lanes, p1, n1), z0);
    [
        lanes.mean_up(half_sum(lanes, r, p1), z0),
        lanes.mean_up(half_sum(lanes, r, n1), z0),
    ]
}

/// Halve the rows of a picture: one row `out` of six.
#[inline(always)]
pub(super) fn halve_down<L: Lanes>(lanes: L, rows: [&[Block]; 6], out: &mut [Block]) {
    let [a, b, c, d, e, f] = rows.map(|row| words::<L>(&row[..out.len()]));
    for (at, out) in words_mut::<L>(out).iter_mut().enumerate() {
        *out = shrink(lanes, [a[at], b[at], c[at], d[at], e[at], f[at]]);
    }
}

/// Double the rows of a picture: two rows of three.
#[inline(always)]
pub(super) fn double_down<L: Lanes>(
    lanes: L,
    rows: [&[Block]; 3],
    [upper, lower]: [&mut [Block]; 2],
) {
    let [a, b, c] = rows.map(|row| words::<L>(&row[..upper.len()]));
    let pairs = words_mut::<L>(upper).iter_mut().zip(words_mut::<L>(lower));
    for (at, (upper, lower)) in pairs.enumerate() {
        [*upper, *lower] = expand(lanes, [a[at], b[at], c[at]]);
    }
}

/// Halve a `line` that starts at [`EDGE`]. `halves` have room for its even and
/// odd samples.
#[inline(always)]
pub(super) fn halve_across<L: Lanes>(
    lanes: L,
    line: &[u16],
    halves: &mut [Vec<u16>; 2],
    out: &mut [Block],
) {
    let out = words_mut::<L>(out);
    let count = out.len() * L::COUNT + 2;
    let [even, odd] = halves.each_mut().map(|half| &mut half[..count]);
    let pairs = line[EDGE - 4..].chunks_exact(2);
    for ((pair, even), odd) in pairs.zip(&mut *even).zip(&mut *odd) {
        (*even, *odd) = (pair[0], pair[1]);
    }
    let mut start = 0;
    for out in out {
        let end = start + L::COUNT + 2;
        let (even, odd) = (&even[start..end], &odd[start..end]);
        start += L::COUNT;
        let samples = [
            lanes.load(even),
            lanes.load(odd),
            lanes.load(&even[1..]),
            lanes.load(&odd[1..]),
            lanes.load(&even[2..]),
            lanes.load(&odd[2..]),
        ];
        *out = shrink(lanes, samples);
    }
}

/// Two registers of doubled samples from `start` of a line on.
#[inline(always)]
fn doubled_at<L: Lanes>(lanes: L, line: &[u16], start: usize) -> [L::Words; 2] {
    let line = &line[start..start + L::COUNT + 2];
    let samples = [
        lanes.load(line),
        lanes.load(&line[1..]),
        lanes.load(&line[2..]),
    ];
    let [left, right] = expand(lanes, samples);
    lanes.interleave(left, right)
}

/// Double a `line` that starts at [`EDGE`].
#[inline(always)]
pub(super) fn double_across<L: Lanes>(lanes: L, line: &[u16], out: &mut [Block]) {
    let mut start = EDGE - 2;
    let mut pairs = words_mut::<L>(out).chunks_exact_mut(2);
    for pair in &mut pairs {
        pair.copy_from_slice(&doubled_at(lanes, line, start));
        start += L::COUNT;
    }
    if let [last] = pairs.into_remainder() {
        [*last, _] = doubled_at(lanes, line, start);
    }
}
