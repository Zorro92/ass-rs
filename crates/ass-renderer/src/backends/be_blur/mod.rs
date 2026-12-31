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
use alloc::vec;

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
    let stride = width * channels;
    let mut sums = vec![0; buf.len() + 2 * stride];
    if passes > 1 {
        for value in buf.iter_mut() {
            *value = ((*value >> 1) + 1) >> 1;
        }
        for _ in 1..passes {
            blur_pass(buf, &mut sums, stride, channels);
        }
        for value in buf.iter_mut() {
            *value = (*value << 2).wrapping_sub(u8::from(*value > 32));
        }
    }
    blur_pass(buf, &mut sums, stride, channels);
}

/// One `[1 2 1] × [1 2 1] / 16` pass over rows of `stride` bytes, with
/// neighbouring samples `channels` bytes apart horizontally. `sums` is
/// scratch space for the horizontal sums, with a row of zeros above and below
/// them.
fn blur_pass(buf: &mut [u8], sums: &mut [u16], stride: usize, channels: usize) {
    let rows = buf.chunks_exact(stride);
    for (row, sums) in rows.zip(sums[stride..].chunks_exact_mut(stride)) {
        for (sum, &value) in sums.iter_mut().zip(row) {
            *sum = 2 * u16::from(value);
        }
        for (sum, &left) in sums[channels..].iter_mut().zip(row) {
            *sum += u16::from(left);
        }
        for (sum, &right) in sums.iter_mut().zip(&row[channels..]) {
            *sum += u16::from(right);
        }
    }
    let around = sums.windows(3 * stride).step_by(stride);
    for (row, sums) in buf.chunks_exact_mut(stride).zip(around) {
        let (above, others) = sums.split_at(stride);
        let (middle, below) = others.split_at(stride);
        let sums = above.iter().zip(middle).zip(below);
        for (value, ((above, middle), below)) in row.iter_mut().zip(sums) {
            *value = ((above + 2 * middle + below) >> 4) as u8;
        }
    }
}

#[cfg(test)]
mod tests;
