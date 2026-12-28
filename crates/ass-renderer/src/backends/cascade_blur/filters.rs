//! The cascade blur's 16-bit filters, ported from libass's
//! `c/blur_template.h` (ISC licence). Pixels hold coverage scaled to
//! `0..=0x4000`; everything outside a plane reads as zero. libass stores the
//! planes as vertical stripes for SIMD; these work on rows and give the same
//! values.

/// A row-major plane of 16-bit samples.
pub(super) struct Plane {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) data: Vec<i16>,
}

impl Plane {
    fn row(&self, y: isize) -> Option<&[i16]> {
        let y = usize::try_from(y).ok().filter(|&y| y < self.height)?;
        Some(&self.data[y * self.width..(y + 1) * self.width])
    }
}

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

/// Build a `width`-wide plane where output `x` of each row is `out(row, x)`;
/// `row[PAD + i]` is the source sample at `i` (zero outside the source).
fn map_rows(src: &Plane, width: usize, out: impl Fn(&[i16], usize) -> i16) -> Plane {
    let mut padded = vec![0; src.width + 2 * PAD];
    let mut data = Vec::with_capacity(width * src.height);
    for row in src.data.chunks_exact(src.width.max(1)).take(src.height) {
        padded[PAD..PAD + src.width].copy_from_slice(row);
        data.extend((0..width).map(|x| out(&padded, x)));
    }
    Plane {
        width,
        height: src.height,
        data,
    }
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

pub(super) fn shrink_horz(src: &Plane) -> Plane {
    map_rows(src, (src.width + 5) >> 1, |row, x| {
        let i = PAD + 2 * x;
        shrink([
            row[i - 4],
            row[i - 3],
            row[i - 2],
            row[i - 1],
            row[i],
            row[i + 1],
        ])
    })
}

pub(super) fn shrink_vert(src: &Plane) -> Plane {
    let zero = vec![0; src.width];
    let height = (src.height + 5) >> 1;
    let mut data = Vec::with_capacity(src.width * height);
    for y in 0..height {
        let r: [&[i16]; 6] = rows(src, &zero, 2 * y as isize - 4);
        data.extend((0..src.width).map(|x| shrink(r.map(|row| row[x]))));
    }
    plane(src.width, height, data)
}

pub(super) fn expand_horz(src: &Plane) -> Plane {
    map_rows(src, 2 * src.width + 4, |row, x| {
        let i = PAD + x / 2;
        let pair = expand(row[i - 2], row[i - 1], row[i]);
        if x % 2 == 0 {
            pair.0
        } else {
            pair.1
        }
    })
}

pub(super) fn expand_vert(src: &Plane) -> Plane {
    let zero = vec![0; src.width];
    let height = 2 * src.height + 4;
    let mut data = Vec::with_capacity(src.width * height);
    for m in 0..height / 2 {
        let [p1, z0, n1]: [&[i16]; 3] = rows(src, &zero, m as isize - 2);
        let pairs: Vec<(i16, i16)> = (0..src.width)
            .map(|x| expand(p1[x], z0[x], n1[x]))
            .collect();
        data.extend(pairs.iter().map(|pair| pair.0));
        data.extend(pairs.iter().map(|pair| pair.1));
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

/// 8-bit coverage to the internal `0..=0x4000` scale (libass `stripe_unpack`).
pub(super) fn unpack(src: &[u8], width: usize, height: usize) -> Plane {
    let data = src
        .iter()
        .map(|&s| {
            let s = u16::from(s);
            ((((s << 7) | (s >> 1)) + 1) >> 1) as i16
        })
        .collect();
    Plane {
        width,
        height,
        data,
    }
}

/// Back to 8-bit coverage with libass's 2x2 ordered dither (`stripe_pack`).
pub(super) fn pack(src: &Plane) -> Vec<u8> {
    src.data
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let (x, y) = (i % src.width, i / src.width);
            let dither = match (y % 2, x % 2) {
                (0, 0) => 8,
                (0, _) => 40,
                (_, 0) => 56,
                _ => 24,
            };
            let v = i32::from(v);
            (((v - (v >> 8) + dither) as u16) >> 6) as u8
        })
        .collect()
}
