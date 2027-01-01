//! The cascade blur's halving and doubling filters, ported from libass's
//! `c/blur_template.h` (ISC licence, notice in `mod.rs`). Each halves or
//! doubles a picture in one direction with libass's exact rounding.

use wide::u16x8;

use super::line::EDGE;
use super::samples::{load, LANES};

/// Half the sum of `a` and `b`, rounded up. Compilers know this way to write it
/// as one instruction.
#[inline(always)]
fn mean_up(a: u16x8, b: u16x8) -> u16x8 {
    let (a, b) = (a.to_array(), b.to_array());
    let mean = |k: usize| (u32::from(a[k]) + u32::from(b[k]) + 1) >> 1;
    u16x8::new(core::array::from_fn(|k| mean(k) as u16))
}

/// The samples with all bits flipped.
#[inline(always)]
fn flipped(a: u16x8) -> u16x8 {
    a ^ u16x8::new([u16::MAX; LANES])
}

/// libass `shrink_func`: kernel `[1, 5, 10, 10, 5, 1] / 32` with its exact
/// rounding. Samples are `0..=0x4000`, so two of them add up to 16 bits.
///
/// It takes means that are rounded down. They are those of the flipped samples,
/// rounded up and flipped.
#[inline(always)]
fn shrink([p1p, p1n, z0p, z0n, n1p, n1n]: [u16x8; 6]) -> u16x8 {
    let middle = flipped(z0p + z0n);
    let r = mean_up(flipped(p1p + p1n), flipped(n1p + n1n));
    let r = mean_up(r, middle);
    let r = mean_up(r, flipped(p1n + n1p));
    (flipped(mean_up(r, middle)) + 1) >> 1_i32
}

/// libass `expand_func`: kernels `[5, 10, 1] / 16` and `[1, 10, 5] / 16`.
#[inline(always)]
fn expand([p1, z0, n1]: [u16x8; 3]) -> [u16x8; 2] {
    let half = |sum: u16x8| sum >> 1_i32;
    let r = half(half(p1 + n1) + z0);
    [p1, n1].map(|side| mean_up(half(r + side), z0))
}

/// Halve the rows of a picture: one row `out` of six.
pub(super) fn halve_down(rows: [&[u16x8]; 6], out: &mut [u16x8]) {
    let [a, b, c, d, e, f] = rows.map(|row| &row[..out.len()]);
    for (at, out) in out.iter_mut().enumerate() {
        *out = shrink([a[at], b[at], c[at], d[at], e[at], f[at]]);
    }
}

/// Double the rows of a picture: two rows of three.
pub(super) fn double_down(rows: [&[u16x8]; 3], [upper, lower]: [&mut [u16x8]; 2]) {
    let [a, b, c] = rows.map(|row| &row[..upper.len()]);
    for (at, (upper, lower)) in upper.iter_mut().zip(lower).enumerate() {
        [*upper, *lower] = expand([a[at], b[at], c[at]]);
    }
}

/// Halve a `line` that starts at [`EDGE`]. `halves` have room for its even and
/// odd samples.
pub(super) fn halve_across(line: &[u16], halves: &mut [Vec<u16>; 2], out: &mut [u16x8]) {
    let count = out.len() * LANES + 2;
    let [even, odd] = halves.each_mut().map(|half| &mut half[..count]);
    let pairs = line[EDGE - 4..].chunks_exact(2);
    for ((pair, even), odd) in pairs.zip(&mut *even).zip(&mut *odd) {
        (*even, *odd) = (pair[0], pair[1]);
    }
    for (out, start) in out.iter_mut().zip((0..).step_by(LANES)) {
        let end = start + LANES + 2;
        let (even, odd) = (&even[start..end], &odd[start..end]);
        *out = shrink([
            load(even),
            load(odd),
            load(&even[1..]),
            load(&odd[1..]),
            load(&even[2..]),
            load(&odd[2..]),
        ]);
    }
}

/// Double a `line` that starts at [`EDGE`].
pub(super) fn double_across(line: &[u16], out: &mut [u16x8]) {
    let starts = (EDGE - 2..).step_by(LANES);
    for (out, start) in out.chunks_exact_mut(2).zip(starts) {
        let line = &line[start..start + LANES + 2];
        let [left, right] = expand([load(line), load(&line[1..]), load(&line[2..])]);
        let [a, b, c, d, e, f, g, h] = left.to_array();
        let [i, j, k, l, m, n, o, p] = right.to_array();
        out[0] = u16x8::new([a, i, b, j, c, k, d, l]);
        out[1] = u16x8::new([e, m, f, n, g, o, h, p]);
    }
}
