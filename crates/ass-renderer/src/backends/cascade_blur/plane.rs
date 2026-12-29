//! The 16-bit plane the cascade blur works on, and the conversions from and to
//! 8-bit coverage, ported from libass's `c/blur_template.h` (ISC licence,
//! notice in `mod.rs`).

/// A row-major plane of 16-bit samples.
pub(super) struct Plane {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) data: Vec<i16>,
}

impl Plane {
    pub(super) fn row(&self, y: isize) -> Option<&[i16]> {
        let y = usize::try_from(y).ok().filter(|&y| y < self.height)?;
        Some(&self.data[y * self.width..(y + 1) * self.width])
    }
}

/// Zeros kept on each side of a row, enough for every horizontal filter.
pub(super) const PAD: usize = 16;

/// Call `out(row, data)` for each source row, where `row[PAD + i]` is the
/// source sample at `i` (zero outside the source), and collect what it
/// appends into a `width`-wide plane.
pub(super) fn map_rows(
    src: &Plane,
    width: usize,
    mut out: impl FnMut(&[i16], &mut Vec<i16>),
) -> Plane {
    let mut padded = vec![0; src.width + 2 * PAD];
    let mut data = Vec::with_capacity(width * src.height);
    for row in src.data.chunks_exact(src.width.max(1)).take(src.height) {
        padded[PAD..PAD + src.width].copy_from_slice(row);
        out(&padded, &mut data);
    }
    plane(width, src.height, data)
}

/// The source rows `first..first + N`, with a zero row outside the plane.
pub(super) fn rows<'a, const N: usize>(
    src: &'a Plane,
    zero: &'a [i16],
    first: isize,
) -> [&'a [i16]; N] {
    core::array::from_fn(|k| src.row(first + k as isize).unwrap_or(zero))
}

pub(super) fn plane(width: usize, height: usize, data: Vec<i16>) -> Plane {
    Plane {
        width,
        height,
        data,
    }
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
    let dither_row = |left: i32, right: i32| -> Vec<i32> {
        (0..src.width)
            .map(|x| if x % 2 == 0 { left } else { right })
            .collect()
    };
    let dither = [dither_row(8, 40), dither_row(56, 24)];
    let mut out = Vec::with_capacity(src.data.len());
    for (y, row) in src.data.chunks_exact(src.width.max(1)).enumerate() {
        out.extend(row.iter().zip(&dither[y % 2]).map(|(&v, &dither)| {
            let v = i32::from(v);
            (((v - (v >> 8) + dither) as u16) >> 6) as u8
        }));
    }
    out
}
