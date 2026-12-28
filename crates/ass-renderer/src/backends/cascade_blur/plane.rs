//! The 16-bit plane the cascade blur works on, and the conversions from and
//! to 8-bit coverage, ported from libass's `c/blur_template.h` (ISC licence).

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
