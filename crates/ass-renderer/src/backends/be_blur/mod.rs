//! `\be` edge blur for the software backend: libass's repeated 3×3 box blur.
//!
//! Each pass convolves with the `[1 2 1] × [1 2 1] / 16` kernel (the blur
//! VSFilter uses), counts samples outside the buffer as zero and truncates
//! the result. Like libass, runs of more than one pass do the earlier passes
//! on values scaled down to `0..=64` and the last pass at full 8-bit range,
//! so the output matches libass's bitmaps exactly. The bitmap is first padded
//! by [`padding`], which is how far libass lets the blur spread; whatever
//! spreads further is cut off, as in libass.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use crate::backends::coverage::CoverageTile;

/// Pixels of padding libass adds on each side of a bitmap before blurring it
/// with `passes` passes: the pass count up to 3, then 4 up to 7, then 5.
#[must_use]
pub fn padding(passes: u32) -> u32 {
    match passes {
        0..=3 => passes,
        4..=7 => 4,
        _ => 5,
    }
}

/// Blur `buf` in place with `passes` box-blur passes. `buf` holds
/// `width * height` pixels of `channels` interleaved bytes; each channel is
/// blurred on its own. Nothing happens if `buf` is not exactly that size.
pub fn blur(buf: &mut [u8], width: usize, height: usize, channels: usize, passes: u32) {
    if passes == 0 || channels == 0 || buf.len() != width * height * channels || buf.is_empty() {
        return;
    }
    let mut rows = vec![0u16; buf.len()];
    if passes > 1 {
        for value in buf.iter_mut() {
            *value = ((*value >> 1) + 1) >> 1;
        }
        for _ in 1..passes {
            blur_pass(buf, &mut rows, width * channels, channels);
        }
        for value in buf.iter_mut() {
            let wide = u16::from(*value) << 2;
            *value = u8::try_from(wide - u16::from(*value > 32)).unwrap_or(u8::MAX);
        }
    }
    blur_pass(buf, &mut rows, width * channels, channels);
}

/// One `[1 2 1] × [1 2 1] / 16` pass over rows of `stride` bytes, with
/// neighbouring samples `channels` bytes apart horizontally. `rows` is
/// scratch space the size of `buf` for the horizontal sums.
fn blur_pass(buf: &mut [u8], rows: &mut [u16], stride: usize, channels: usize) {
    for (row, sums) in buf.chunks_exact(stride).zip(rows.chunks_exact_mut(stride)) {
        for (i, sum) in sums.iter_mut().enumerate() {
            let left = if i >= channels { row[i - channels] } else { 0 };
            let right = row.get(i + channels).copied().unwrap_or(0);
            *sum = u16::from(left) + 2 * u16::from(row[i]) + u16::from(right);
        }
    }
    let height = buf.len() / stride;
    for (index, value) in buf.iter_mut().enumerate() {
        let y = index / stride;
        let up = if y > 0 { rows[index - stride] } else { 0 };
        let down = if y + 1 < height {
            rows[index + stride]
        } else {
            0
        };
        let total = up + 2 * rows[index] + down;
        *value = u8::try_from(total >> 4).unwrap_or(u8::MAX);
    }
}

/// Pad a positioned coverage tile by [`padding`]`(passes)` on every side and
/// blur it with `passes` passes. The returned offset is moved up and left by
/// the padding so the tile still lines up with the unblurred one. With zero
/// passes the tile is returned unchanged.
#[must_use]
pub fn blur_tile(tile: (CoverageTile, i32, i32), passes: u32) -> (CoverageTile, i32, i32) {
    if passes == 0 {
        return tile;
    }
    let (tile, x, y) = tile;
    let pad = padding(passes) as usize;
    let (width, height) = (tile.width as usize, tile.height as usize);
    let padded_width = width + 2 * pad;
    let padded_height = height + 2 * pad;
    let mut data = vec![0u8; padded_width * padded_height];
    for (src, dst) in tile
        .data
        .chunks_exact(width.max(1))
        .zip(data.chunks_exact_mut(padded_width).skip(pad))
    {
        dst[pad..pad + width].copy_from_slice(src);
    }
    blur(&mut data, padded_width, padded_height, 1, passes);
    let offset = i32::try_from(pad).unwrap_or(0);
    (
        CoverageTile {
            width: u32::try_from(padded_width).unwrap_or(u32::MAX),
            height: u32::try_from(padded_height).unwrap_or(u32::MAX),
            data: Arc::new(data),
        },
        x - offset,
        y - offset,
    )
}

#[cfg(test)]
mod tests;
