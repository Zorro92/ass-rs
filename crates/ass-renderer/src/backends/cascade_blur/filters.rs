//! The cascade blur's 16-bit filters, ported from libass's
//! `c/blur_template.h` (ISC licence). Pixels hold coverage scaled to
//! `0..=0x4000`; everything outside a plane reads as zero. libass stores the
//! planes as vertical stripes for SIMD; these work on rows and give the same
//! values.

use super::plane::Plane;

/// libass `shrink_func`: kernel `[1, 5, 10, 10, 5, 1] / 32` with its exact
/// rounding.
fn shrink(p: [i16; 6]) -> i16 {
    let [p1p, p1n, z0p, z0n, n1p, n1n] = p.map(i32::from);
    let r = (p1p + p1n + n1p + n1n) >> 1;
    let r = (r + z0p + z0n) >> 1;
    let r = (r + p1n + n1p) >> 1;
    ((r + z0p + z0n + 2) >> 2) as i16
}

/// libass `expand_func`: kernels `[5, 10, 1] / 16` and `[1, 10, 5] / 16`,
/// with the same 16-bit wrapping.
fn expand(p1: i16, z0: i16, n1: i16) -> (i16, i16) {
    let (p1, z0, n1) = (i32::from(p1), i32::from(z0), i32::from(n1));
    let half = |v: i32| i32::from((v as u16) >> 1);
    let r = half(half(p1 + n1) + z0);
    (
        half(half(r + p1) + z0 + 1) as i16,
        half(half(r + n1) + z0 + 1) as i16,
    )
}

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

/// Zeros kept on each side of a row, enough for every horizontal filter.
const PAD: usize = 16;

/// Call `out(row, data)` for each source row, where `row[PAD + i]` is the
/// source sample at `i` (zero outside the source), and collect what it
/// appends into a `width`-wide plane.
fn map_rows(src: &Plane, width: usize, mut out: impl FnMut(&[i16], &mut Vec<i16>)) -> Plane {
    let mut padded = vec![0; src.width + 2 * PAD];
    let mut data = Vec::with_capacity(width * src.height);
    for row in src.data.chunks_exact(src.width.max(1)).take(src.height) {
        padded[PAD..PAD + src.width].copy_from_slice(row);
        out(&padded, &mut data);
    }
    plane(width, src.height, data)
}

/// The source rows `first..first + N`, with a zero row outside the plane.
fn rows<'a, const N: usize>(src: &'a Plane, zero: &'a [i16], first: isize) -> [&'a [i16]; N] {
    core::array::from_fn(|k| src.row(first + k as isize).unwrap_or(zero))
}

fn plane(width: usize, height: usize, data: Vec<i16>) -> Plane {
    Plane {
        width,
        height,
        data,
    }
}

/// Append `shrink` of the six lines, sample by sample.
fn shrink_lines(lines: [&[i16]; 6], out: &mut Vec<i16>) {
    let [a, b, c, d, e, f] = lines;
    out.extend(
        a.iter()
            .zip(b)
            .zip(c)
            .zip(d)
            .zip(e)
            .zip(f)
            .map(|(((((&a, &b), &c), &d), &e), &f)| shrink([a, b, c, d, e, f])),
    );
}

/// The `width` samples of one phase (even or odd) of a padded row that feed
/// `shrink_horz`'s output `0..width` at tap pair `offset`.
fn phase_line(half: &[i16], offset: usize, width: usize) -> &[i16] {
    let start = PAD / 2 + offset - 2;
    &half[start..start + width]
}

pub(super) fn shrink_horz(src: &Plane) -> Plane {
    let width = (src.width + 5) >> 1;
    let mut even = Vec::with_capacity(width + PAD);
    let mut odd = Vec::with_capacity(width + PAD);
    map_rows(src, width, |row, out| {
        even.clear();
        odd.clear();
        even.extend(row.iter().step_by(2));
        odd.extend(row.iter().skip(1).step_by(2));
        let line = |half, offset| phase_line(half, offset, width);
        let lines = [
            line(&even, 0),
            line(&odd, 0),
            line(&even, 1),
            line(&odd, 1),
            line(&even, 2),
            line(&odd, 2),
        ];
        shrink_lines(lines, out);
    })
}

pub(super) fn shrink_vert(src: &Plane) -> Plane {
    let zero = vec![0; src.width];
    let height = (src.height + 5) >> 1;
    let mut data = Vec::with_capacity(src.width * height);
    for y in 0..height {
        shrink_lines(rows(src, &zero, 2 * y as isize - 4), &mut data);
    }
    plane(src.width, height, data)
}

pub(super) fn expand_horz(src: &Plane) -> Plane {
    let pairs = src.width + 2;
    map_rows(src, 2 * pairs, |row, out| {
        let line = |offset: usize| &row[PAD - 2 + offset..PAD - 2 + offset + pairs];
        let start = out.len();
        out.resize(start + 2 * pairs, 0);
        let triples = line(0).iter().zip(line(1)).zip(line(2));
        for (dst, ((&p1, &z0), &n1)) in out[start..].chunks_exact_mut(2).zip(triples) {
            let (left, right) = expand(p1, z0, n1);
            dst[0] = left;
            dst[1] = right;
        }
    })
}

pub(super) fn expand_vert(src: &Plane) -> Plane {
    let zero = vec![0; src.width];
    let height = 2 * src.height + 4;
    let mut data = Vec::with_capacity(src.width * height);
    for m in 0..height / 2 {
        let [p1, z0, n1]: [&[i16]; 3] = rows(src, &zero, m as isize - 2);
        let triples = || p1.iter().zip(z0).zip(n1);
        data.extend(triples().map(|((&p1, &z0), &n1)| expand(p1, z0, n1).0));
        data.extend(triples().map(|((&p1, &z0), &n1)| expand(p1, z0, n1).1));
    }
    plane(src.width, height, data)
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
