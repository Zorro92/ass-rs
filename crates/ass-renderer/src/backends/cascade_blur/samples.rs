//! The 16-bit samples the cascade blur works on, and the conversions from and to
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

/// The blocks of a row of this `width`. Their number is even, so that they make
/// whole registers of 8-bit samples.
pub(super) const fn blocks(width: usize) -> usize {
    2 * width.div_ceil(BYTES)
}

/// 8-bit coverage in the internal `0..=0x4000` scale (libass `stripe_unpack`),
/// with zeros after it.
pub(super) fn unpack(row: &[u8], out: &mut [u16x8]) {
    let scaled = |bytes| {
        let bytes = u8x16::new(bytes);
        [u16x8::from_u8x16_low(bytes), u16x8::from_u8x16_high(bytes)]
            .map(|block| (((block << 7_i32) | (block >> 1_i32)) + 1) >> 1_i32)
    };
    let whole = row.chunks_exact(BYTES);
    let rest = whole.remainder();
    let (pairs, last) = out.split_at_mut(row.len() / BYTES * 2);
    for (samples, pair) in whole.zip(pairs.chunks_exact_mut(2)) {
        let mut bytes = [0; BYTES];
        bytes.copy_from_slice(samples);
        pair.copy_from_slice(&scaled(bytes));
    }
    if let [first, second, ..] = last {
        let mut bytes = [0; BYTES];
        bytes[..rest.len()].copy_from_slice(rest);
        [*first, *second] = scaled(bytes);
    }
}

/// Row `y` of a picture back to 8-bit coverage with libass's 2x2 ordered dither
/// (`stripe_pack`).
pub(super) fn pack(row: &[u16x8], y: usize, packed: &mut [u8]) {
    let dither = DITHER[y % 2];
    let dithered = |block: u16x8| signed((block - (block >> 8_i32) + dither) >> 6_i32);
    for (pair, packed) in row.chunks_exact(2).zip(packed.chunks_exact_mut(BYTES)) {
        let bytes = u8x16::narrow_i16x8(dithered(pair[0]), dithered(pair[1]));
        packed.copy_from_slice(&bytes.to_array());
    }
}

/// The same bits as signed samples.
#[inline(always)]
pub(super) fn signed(block: u16x8) -> i16x8 {
    i16x8::new(block.to_array().map(|sample| sample as i16))
}

/// The first samples of a line.
#[inline(always)]
pub(super) fn load(line: &[u16]) -> u16x8 {
    let line = &line[..LANES];
    u16x8::new(core::array::from_fn(|k| line[k]))
}
