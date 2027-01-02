//! Tests for the `\be` box blur, including a line-by-line port of
//! libass's C blur used as a reference.
//!
//! The reference is ported from libass and keeps its notices.
//! `c/c_be_blur.c`:
//!
//! Copyright (C) 2009-2022 libass contributors
//!
//! Permission to use, copy, modify, and distribute this software for any
//! purpose with or without fee is hereby granted, provided that the above
//! copyright notice and this permission notice appear in all copies.
//!
//! THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
//! WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
//! ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
//! WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
//! ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
//! OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
//!
//! `ass_bitmap.c`:
//!
//! Copyright (C) 2006 Evgeniy Stepanov <eugeni.stepanov@gmail.com>
//! Copyright (C) 2011 Grigori Goronzy <greg@chown.ath.cx>
//! Copyright (c) 2011-2014, Yu Zhuohuang <yuzhuohuang@qq.com>
//!
//! Permission to use, copy, modify, and distribute this software for any
//! purpose with or without fee is hereby granted, provided that the above
//! copyright notice and this permission notice appear in all copies.
//!
//! THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
//! WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
//! ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
//! WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
//! ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
//! OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

use super::{blur, padding};
use crate::backends::blur::blur_tile;
use crate::backends::cascade_blur::BlurMemory;
use crate::backends::coverage::{ops::Positioned, CoverageTile};
use crate::backends::pixel_memory::PixelMemory;

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

#[test]
fn padding_follows_libass() {
    let pads: Vec<u32> = [0, 1, 2, 3, 4, 7, 8, 127].map(padding).to_vec();
    assert_eq!(pads, vec![0, 1, 2, 3, 4, 4, 5, 5]);
}

#[test]
fn single_pass_spreads_a_dot_with_the_vsfilter_kernel() {
    let mut buf = vec![0u8; 9];
    buf[4] = 255;
    blur(&mut buf, 3, 3, 1, 1);
    assert_eq!(buf, vec![15, 31, 15, 31, 63, 31, 15, 31, 15]);
}

#[test]
fn edges_count_outside_samples_as_zero() {
    let mut buf = vec![255u8; 4];
    blur(&mut buf, 2, 2, 1, 1);
    assert_eq!(buf, vec![143; 4]);
}

#[test]
fn several_passes_use_six_bit_middle_passes() {
    let mut buf = vec![0u8; 25];
    buf[12] = 255;
    blur(&mut buf, 5, 5, 1, 2);
    assert_eq!(&buf[10..15], &[6, 24, 36, 24, 6]);
    assert_eq!(buf[0], 1);
    assert_eq!(buf[6], 16);
}

#[test]
fn channels_are_blurred_separately() {
    let mut rgba = vec![0u8; 3 * 4];
    rgba[4..8].copy_from_slice(&[255, 0, 128, 255]);
    blur(&mut rgba, 3, 1, 4, 1);
    assert_eq!(&rgba[0..4], &[31, 0, 16, 31]);
    assert_eq!(&rgba[4..8], &[63, 0, 32, 63]);
}

/// libass's single-pass blur (`ass_be_blur_c`), ported line by line with
/// its sliding column sums, as an independent reference.
fn reference_pass(buf: &mut [u8], width: usize, height: usize) {
    let mut col_pix = vec![0u16; width];
    let mut col_sum = vec![0u16; width];
    let mut sum = u16::from(buf[0]);
    for x in 1..width {
        let next = u16::from(buf[x - 1]) + u16::from(buf[x]);
        let pix = sum + next;
        sum = next;
        col_pix[x - 1] = pix;
        col_sum[x - 1] = pix;
    }
    col_pix[width - 1] = sum + u16::from(buf[width - 1]);
    col_sum[width - 1] = col_pix[width - 1];
    for y in 1..height {
        let (dst, src) = ((y - 1) * width, y * width);
        let mut sum = u16::from(buf[src]);
        for x in 1..=width {
            let pix = if x < width {
                let next = u16::from(buf[src + x - 1]) + u16::from(buf[src + x]);
                let pix = sum + next;
                sum = next;
                pix
            } else {
                sum + u16::from(buf[src + x - 1])
            };
            let column = col_pix[x - 1] + pix;
            col_pix[x - 1] = pix;
            buf[dst + x - 1] = u8::try_from((col_sum[x - 1] + column) >> 4).unwrap();
            col_sum[x - 1] = column;
        }
    }
    let last = (height - 1) * width;
    for x in 0..width {
        buf[last + x] = u8::try_from((col_sum[x] + col_pix[x]) >> 4).unwrap();
    }
}

/// libass's `ass_synth_blur` box-blur part, built on [`reference_pass`].
fn reference_blur(buf: &mut [u8], width: usize, height: usize, passes: u32) {
    if passes > 1 {
        for value in buf.iter_mut() {
            *value = ((*value >> 1) + 1) >> 1;
        }
        for _ in 1..passes {
            reference_pass(buf, width, height);
        }
        for value in buf.iter_mut() {
            *value = u8::try_from((u16::from(*value) << 2) - u16::from(*value > 32)).unwrap();
        }
    }
    reference_pass(buf, width, height);
}

#[test]
fn matches_libass_reference_on_varied_bitmaps() {
    let mut seed = 0x2545_f491_u32;
    for (width, height) in [(2, 2), (7, 3), (16, 11), (33, 17)] {
        let mut image: Vec<u8> = (0..width * height)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                if seed % 3 == 0 {
                    0
                } else {
                    seed.to_le_bytes()[1]
                }
            })
            .collect();
        image[0] = 255;
        for passes in [1, 2, 3, 5, 9] {
            let mut ours = image.clone();
            let mut theirs = image.clone();
            blur(&mut ours, width, height, 1, passes);
            reference_blur(&mut theirs, width, height, passes);
            assert_eq!(ours, theirs, "{width}x{height}, {passes} passes");
        }
    }
}

#[test]
fn wrong_size_or_zero_passes_leave_the_buffer_alone() {
    let mut buf = vec![255u8; 5];
    blur(&mut buf, 2, 2, 1, 1);
    blur(&mut buf[..4], 2, 2, 1, 0);
    assert_eq!(buf, vec![255; 5]);
}

/// `tile` with a `\be` of these `passes` and no `\blur`.
fn softened(tile: Positioned, passes: u32) -> Positioned {
    let (blurs, memory) = (&mut BlurMemory::default(), &mut PixelMemory::default());
    blur_tile(tile, (0.0, 0.0), passes, blurs, memory)
}

#[test]
fn blur_tile_pads_and_moves_the_offset() {
    let tile = CoverageTile {
        width: 1,
        height: 1,
        data: Arc::new(vec![255]),
    };
    let (blurred, x, y) = softened((tile, 10, 20), 1);
    assert_eq!((blurred.width, blurred.height, x, y), (3, 3, 9, 19));
    assert_eq!(*blurred.data, vec![15, 31, 15, 31, 63, 31, 15, 31, 15]);
}

#[test]
fn blur_tile_without_passes_is_unchanged() {
    let tile = CoverageTile {
        width: 2,
        height: 1,
        data: Arc::new(vec![1, 2]),
    };
    let (same, x, y) = softened((tile, 3, 4), 0);
    assert_eq!(
        (same.width, x, y, same.data.as_slice()),
        (2, 3, 4, &[1u8, 2][..])
    );
}

#[test]
fn rgba_passes_match_each_channel_blurred_alone() {
    let (width, height) = (6, 5);
    let rgba: Vec<u8> = (0..width * height * 4)
        .map(|i| u8::try_from((i * 37) % 256).unwrap())
        .collect();
    let mut blurred = rgba.clone();
    blur(&mut blurred, width, height, 4, 3);
    for channel in 0..4 {
        let mut plane: Vec<u8> = rgba.iter().skip(channel).step_by(4).copied().collect();
        blur(&mut plane, width, height, 1, 3);
        let ours: Vec<u8> = blurred.iter().skip(channel).step_by(4).copied().collect();
        assert_eq!(ours, plane, "channel {channel}");
    }
}

#[test]
fn blur_tile_pads_by_the_libass_padding() {
    let tile = CoverageTile {
        width: 2,
        height: 1,
        data: Arc::new(vec![255, 255]),
    };
    let (blurred, x, y) = softened((tile, 0, 0), 6);
    assert_eq!((blurred.width, blurred.height, x, y), (10, 9, -4, -4));
    assert_eq!(blurred.data.len(), 90);
    assert!(blurred.data[4 * 10 + 4] > 0 && blurred.data[0] == 0);
}
