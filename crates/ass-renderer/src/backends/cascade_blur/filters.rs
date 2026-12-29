//! The cascade blur's 16-bit main filter, ported from libass's
//! `c/blur_template.h` (ISC licence, notice in `mod.rs`). Pixels hold coverage
//! scaled to `0..=0x4000`; everything outside a plane reads as zero. libass
//! stores the planes as vertical stripes for SIMD; these work on rows and give
//! the same values.

use super::plane::{plane, rows, Plane, PAD};

/// One row of the main filter: `center` plus, for each tap `t`, the weight
/// `param[t - 1]` times the differences of `side(t)` (the rows `t` before and
/// after) from it, rounded like libass. Written as whole-row loops so they
/// vectorize; the sum of the two products equals libass's two-step sum.
fn main_row<'a>(
    center: &[i16],
    param: &[i16],
    acc: &mut Vec<i32>,
    side: impl Fn(usize) -> (&'a [i16], &'a [i16]),
    out: &mut Vec<i16>,
) {
    acc.clear();
    acc.resize(center.len(), 0x8000);
    for (t, &weight) in (1..).zip(param) {
        let weight = i32::from(weight);
        let (before, after) = side(t);
        for (((sum, &c), &b), &a) in acc.iter_mut().zip(center).zip(before).zip(after) {
            let diff = i32::from(b.wrapping_sub(c)) + i32::from(a.wrapping_sub(c));
            *sum = sum.wrapping_add(diff.wrapping_mul(weight));
        }
    }
    out.extend(
        center
            .iter()
            .zip(acc.iter())
            .map(|(&c, &sum)| c.wrapping_add((sum >> 16) as i16)),
    );
}

pub(super) fn blur_horz(src: &Plane, param: &[i16]) -> Plane {
    let n = param.len();
    let width = src.width + 2 * n;
    let mut padded = vec![0; src.width + 2 * PAD];
    let mut acc = Vec::with_capacity(width);
    let mut data = Vec::with_capacity(width * src.height);
    for row in src.data.chunks_exact(src.width.max(1)).take(src.height) {
        padded[PAD..PAD + src.width].copy_from_slice(row);
        let start = PAD - n;
        let line = |offset: usize| &padded[offset..offset + width];
        main_row(
            line(start),
            param,
            &mut acc,
            |t| (line(start - t), line(start + t)),
            &mut data,
        );
    }
    plane(width, src.height, data)
}

pub(super) fn blur_vert(src: &Plane, param: &[i16]) -> Plane {
    let n = param.len();
    let zero = vec![0; src.width];
    let height = src.height + 2 * n;
    let mut acc = Vec::with_capacity(src.width);
    let mut data = Vec::with_capacity(src.width * height);
    for y in 0..height {
        let r: [&[i16]; 17] = rows(src, &zero, y as isize - 2 * n as isize);
        main_row(r[n], param, &mut acc, |t| (r[n - t], r[n + t]), &mut data);
    }
    plane(src.width, height, data)
}
