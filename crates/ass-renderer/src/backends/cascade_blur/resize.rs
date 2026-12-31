//! The cascade blur's halving and doubling filters, ported from libass's
//! `c/blur_template.h` (ISC licence, notice in `mod.rs`). Each halves or
//! doubles a plane in one direction with libass's exact rounding.

use wide::u16x8;

use super::plane::{Planes, LANES, PAD};

/// Half the sum of `a` and `b`, which may take more than 16 bits, rounded down.
#[inline(always)]
fn half_sum(a: u16x8, b: u16x8) -> u16x8 {
    (a & b) + ((a ^ b) >> 1_i32)
}

/// libass `shrink_func`: kernel `[1, 5, 10, 10, 5, 1] / 32` with its exact
/// rounding. Samples are `0..=0x4000`, so two of them add up to 16 bits.
#[inline(always)]
fn shrink([p1p, p1n, z0p, z0n, n1p, n1n]: [u16x8; 6]) -> u16x8 {
    let middle = z0p + z0n;
    let r = half_sum(p1p + p1n, n1p + n1n);
    let r = half_sum(r, middle);
    let r = half_sum(r, p1n + n1p);
    (half_sum(r, middle) + 1) >> 1_i32
}

/// libass `expand_func`: kernels `[5, 10, 1] / 16` and `[1, 10, 5] / 16`,
/// with the same 16-bit wrapping.
#[inline(always)]
fn expand([p1, z0, n1]: [u16x8; 3]) -> [u16x8; 2] {
    let half = |sum: u16x8| sum >> 1_i32;
    let r = half(half(p1 + n1) + z0);
    [p1, n1].map(|side| half(half(r + side) + z0 + 1))
}

/// The first samples of a line.
#[inline(always)]
fn load(line: &[u16]) -> u16x8 {
    let line = &line[..LANES];
    u16x8::new(core::array::from_fn(|k| line[k]))
}

pub(super) fn shrink_horz(planes: &mut Planes) {
    let width = planes.current.width;
    let mut even = vec![0; width.div_ceil(LANES) * LANES / 2 + PAD];
    let mut odd = even.clone();
    planes.across((width + 5) >> 1, |row, out| {
        for ((pair, even), odd) in row.chunks_exact(2).zip(&mut even).zip(&mut odd) {
            (*even, *odd) = (pair[0], pair[1]);
        }
        let starts = (PAD / 2 - 2..).step_by(LANES);
        for (out, start) in out.iter_mut().zip(starts) {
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
    });
}

pub(super) fn shrink_vert(planes: &mut Planes) {
    let blocks = planes.current.width.div_ceil(LANES);
    let zero = vec![u16x8::ZERO; blocks];
    planes.down((planes.current.height + 5) >> 1, |src, out| {
        for (y, out) in out.chunks_exact_mut(blocks).enumerate() {
            let rows = src.rows(&zero, 2 * y as isize - 4);
            let [a, b, c, d, e, f] = rows.map(|row| &row[..out.len()]);
            for (at, out) in out.iter_mut().enumerate() {
                *out = shrink([a[at], b[at], c[at], d[at], e[at], f[at]]);
            }
        }
    });
}

pub(super) fn expand_horz(planes: &mut Planes) {
    planes.across(2 * (planes.current.width + 2), |row, out| {
        let starts = (PAD - 2..).step_by(LANES);
        for (out, start) in out.chunks_mut(2).zip(starts) {
            let row = &row[start..start + LANES + 2];
            let [left, right] = expand([load(row), load(&row[1..]), load(&row[2..])]);
            let [a, b, c, d, e, f, g, h] = left.to_array();
            let [i, j, k, l, m, n, o, p] = right.to_array();
            out[0] = u16x8::new([a, i, b, j, c, k, d, l]);
            if let Some(out) = out.get_mut(1) {
                *out = u16x8::new([e, m, f, n, g, o, h, p]);
            }
        }
    });
}

pub(super) fn expand_vert(planes: &mut Planes) {
    let blocks = planes.current.width.div_ceil(LANES);
    let zero = vec![u16x8::ZERO; blocks];
    planes.down(2 * (planes.current.height + 2), |src, out| {
        for (y, out) in out.chunks_exact_mut(2 * blocks).enumerate() {
            let rows = src.rows(&zero, y as isize - 2);
            let [a, b, c] = rows.map(|row| &row[..blocks]);
            let (upper, lower) = out.split_at_mut(blocks);
            for (at, (upper, lower)) in upper.iter_mut().zip(lower).enumerate() {
                [*upper, *lower] = expand([a[at], b[at], c[at]]);
            }
        }
    });
}
