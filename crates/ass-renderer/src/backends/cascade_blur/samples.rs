//! The 16-bit samples the cascade blur works on, and the conversions from and to
//! 8-bit coverage, ported from libass's `c/blur_template.h` (ISC licence,
//! notice in `mod.rs`).

use bytemuck::{bytes_of_mut, cast_slice, Zeroable};

use crate::backends::lanes::{words, words_mut, Block, Lanes, BLOCK};

/// The dither of even and odd rows.
const DITHER: [[Block; 1]; 2] = [
    [Block([
        8, 40, 8, 40, 8, 40, 8, 40, 8, 40, 8, 40, 8, 40, 8, 40,
    ])],
    [Block([
        56, 24, 56, 24, 56, 24, 56, 24, 56, 24, 56, 24, 56, 24, 56, 24,
    ])],
];

/// The blocks of a row of this `width`.
pub(super) const fn blocks(width: usize) -> usize {
    width.div_ceil(BLOCK)
}

/// Bytes in the internal `0..=0x4000` scale: 64 times and a quarter, rounded.
#[inline(always)]
fn scaled<L: Lanes>(lanes: L, samples: L::Words) -> L::Words {
    let quarter = lanes.shift_right::<2>(lanes.add(samples, lanes.splat(2)));
    lanes.add(lanes.shift_left::<6>(samples), quarter)
}

/// 8-bit coverage in the internal `0..=0x4000` scale (libass `stripe_unpack`),
/// with zeros after it.
#[inline(always)]
pub(super) fn unpack<L: Lanes>(lanes: L, row: &[u8], out: &mut [Block]) {
    let size = size_of::<L::Bytes>();
    let whole = row.chunks_exact(size);
    let mut last = L::Bytes::zeroed();
    bytes_of_mut(&mut last)[..whole.remainder().len()].copy_from_slice(whole.remainder());
    let (pairs, rest) = words_mut::<L>(out).split_at_mut(row.len() / size * 2);
    for (pair, row) in pairs.chunks_exact_mut(2).zip(whole) {
        let mut bytes = L::Bytes::zeroed();
        bytes_of_mut(&mut bytes).copy_from_slice(row);
        let [first, second] = lanes.widen(bytes);
        (pair[0], pair[1]) = (scaled(lanes, first), scaled(lanes, second));
    }
    for (out, samples) in rest.iter_mut().zip(lanes.widen(last)) {
        *out = scaled(lanes, samples);
    }
}

/// Two registers of samples as bytes, once `dither` is added to them.
#[inline(always)]
fn dithered<L: Lanes>(lanes: L, pair: [L::Words; 2], dither: L::Words) -> [L::Bytes; 1] {
    let [first, second] = pair.map(
        #[inline(always)]
        |samples| {
            let less = lanes.sub(samples, lanes.shift_right::<8>(samples));
            lanes.shift_right::<6>(lanes.add(less, dither))
        },
    );
    [lanes.narrow(first, second)]
}

/// Row `y` of a picture back to 8-bit coverage with libass's 2x2 ordered dither
/// (`stripe_pack`).
#[inline(always)]
pub(super) fn pack<L: Lanes>(lanes: L, row: &[Block], y: usize, packed: &mut [[u8; BLOCK]]) {
    let dither = words::<L>(&DITHER[y % 2])[0];
    let pairs = words::<L>(row).chunks_exact(2);
    let last = pairs.remainder();
    let mut packed = packed.chunks_exact_mut(size_of::<L::Bytes>() / BLOCK);
    for (pair, packed) in pairs.zip(&mut packed) {
        let bytes = dithered(lanes, [pair[0], pair[1]], dither);
        packed.copy_from_slice(cast_slice(&bytes));
    }
    if let ([last], [packed]) = (last, packed.into_remainder()) {
        let bytes = dithered(lanes, [*last; 2], dither);
        *packed = cast_slice(&bytes)[0];
    }
}
