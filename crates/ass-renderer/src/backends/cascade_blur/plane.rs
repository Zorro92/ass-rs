//! The 16-bit planes the cascade blur works on, and the conversions from and to
//! 8-bit coverage, ported from libass's `c/blur_template.h` (ISC licence,
//! notice in `mod.rs`).

use wide::{i16x8, u16x8, u8x16};

/// How many samples a block has. All of them are worked on at once.
pub(super) const LANES: usize = 8;

/// How many 8-bit samples a register holds.
const BYTES: usize = 2 * LANES;

/// The dither of even and odd rows.
const DITHER: [u16x8; 2] = [
    u16x8::new([8, 40, 8, 40, 8, 40, 8, 40]),
    u16x8::new([56, 24, 56, 24, 56, 24, 56, 24]),
];

/// Zeros kept on each side of a row, enough for every filter that works
/// across.
pub(super) const PAD: usize = 24;

/// Rows of 16-bit samples. Each starts with a new block, and the samples after
/// its end are zero.
#[derive(Default)]
pub(super) struct Plane {
    pub(super) width: usize,
    pub(super) height: usize,
    /// The rows, and what is left of larger planes after them.
    data: Vec<u16x8>,
}

impl Plane {
    /// The rows from the top on.
    pub(super) fn all_rows(&self) -> impl Iterator<Item = &[u16x8]> {
        let blocks = self.width.div_ceil(LANES);
        self.data.chunks_exact(blocks.max(1)).take(self.height)
    }

    /// The rows `first..first + N`, with a `zero` row outside the plane.
    pub(super) fn rows<'a, const N: usize>(
        &'a self,
        zero: &'a [u16x8],
        first: isize,
    ) -> [&'a [u16x8]; N] {
        let blocks = self.width.div_ceil(LANES);
        core::array::from_fn(|k| {
            let row = usize::try_from(first + k as isize).ok();
            let row = row.filter(|&y| y < self.height);
            row.map_or(zero, |y| &self.data[y * blocks..(y + 1) * blocks])
        })
    }
}

/// The plane that is blurred, and the memory for what each step makes of it.
#[derive(Default)]
pub(super) struct Planes {
    pub(super) current: Plane,
    next: Vec<u16x8>,
    line: Vec<u16>,
}

impl Planes {
    /// Start with 8-bit coverage, in the internal `0..=0x4000` scale (libass
    /// `stripe_unpack`).
    pub(super) fn unpack(&mut self, src: &[u8], width: usize, height: usize) {
        let scaled = |bytes| {
            let bytes = u8x16::new(bytes);
            [u16x8::from_u8x16_low(bytes), u16x8::from_u8x16_high(bytes)]
                .map(|block| (((block << 7_i32) | (block >> 1_i32)) + 1) >> 1_i32)
        };
        self.step((width, height), |_, _, out| {
            let rows = out.chunks_exact_mut(width.div_ceil(LANES));
            for (row, out) in src.chunks_exact(width).zip(rows) {
                let whole = row.chunks_exact(BYTES);
                let rest = whole.remainder();
                let (pairs, last) = out.split_at_mut(width / BYTES * 2);
                for (samples, pair) in whole.zip(pairs.chunks_exact_mut(2)) {
                    let mut bytes = [0; BYTES];
                    bytes.copy_from_slice(samples);
                    pair.copy_from_slice(&scaled(bytes));
                }
                if !rest.is_empty() {
                    let mut bytes = [0; BYTES];
                    bytes[..rest.len()].copy_from_slice(rest);
                    last.copy_from_slice(&scaled(bytes)[..last.len()]);
                }
            }
        });
    }

    /// Go on with the plane of this width and height that `draw` makes of the
    /// current one, all blocks of it. It may use the last argument as well.
    fn step(
        &mut self,
        (width, height): (usize, usize),
        draw: impl FnOnce(&Plane, &mut Vec<u16>, &mut [u16x8]),
    ) {
        let length = width.div_ceil(LANES) * height;
        if self.next.len() < length {
            self.next.resize(length, u16x8::ZERO);
        }
        draw(&self.current, &mut self.line, &mut self.next[..length]);
        core::mem::swap(&mut self.current.data, &mut self.next);
        (self.current.width, self.current.height) = (width, height);
    }

    /// Go on with a plane of this `height` that `draw` makes of the current one.
    pub(super) fn down(&mut self, height: usize, draw: impl FnOnce(&Plane, &mut [u16x8])) {
        self.step((self.current.width, height), |src, _, out| draw(src, out));
    }

    /// Go on with rows of this `width` that `draw` makes of the current ones. It
    /// gets a row with [`PAD`] zeros on each side at least.
    pub(super) fn across(&mut self, width: usize, mut draw: impl FnMut(&[u16], &mut [u16x8])) {
        self.step((width, self.current.height), |src, line, out| {
            line.clear();
            line.resize(src.width.next_multiple_of(LANES) + 2 * PAD, 0);
            let rows = out.chunks_exact_mut(width.div_ceil(LANES));
            for (row, out) in src.all_rows().zip(rows) {
                for (block, samples) in row.iter().zip(line[PAD..].chunks_exact_mut(LANES)) {
                    samples.copy_from_slice(&block.to_array());
                }
                draw(line, out);
            }
        });
    }

    /// The bytes that the planes take.
    pub(super) fn kept_bytes(&self) -> usize {
        let blocks = self.current.data.capacity() + self.next.capacity();
        blocks * size_of::<u16x8>() + self.line.capacity() * size_of::<u16>()
    }

    /// Back to 8-bit coverage with libass's 2x2 ordered dither (`stripe_pack`).
    pub(super) fn pack(&self) -> Vec<u8> {
        let Plane { width, height, .. } = self.current;
        let mut packed = vec![0; width * height];
        let rows = packed.chunks_exact_mut(width.max(1));
        for (y, (row, out)) in self.current.all_rows().zip(rows).enumerate() {
            let dithered =
                |block: u16x8| signed((block - (block >> 8_i32) + DITHER[y % 2]) >> 6_i32);
            let bytes =
                |first, second| u8x16::narrow_i16x8(dithered(first), dithered(second)).to_array();
            let mut whole = out.chunks_exact_mut(BYTES);
            for (blocks, out) in row.chunks_exact(2).zip(&mut whole) {
                out.copy_from_slice(&bytes(blocks[0], blocks[1]));
            }
            let rest = whole.into_remainder();
            if let Some((&first, second)) = row[width / BYTES * 2..].split_first() {
                let second = second.first().copied().unwrap_or(u16x8::ZERO);
                rest.copy_from_slice(&bytes(first, second)[..rest.len()]);
            }
        }
        packed
    }
}

/// The same bits as signed samples.
#[inline(always)]
pub(super) fn signed(block: u16x8) -> i16x8 {
    i16x8::new(block.to_array().map(|sample| sample as i16))
}
