//! libass's cascade Gaussian blur, ported from `ass_blur.c` and
//! `c/blur_template.h` (ISC licence).
//!
//! A large Gaussian is approximated by halving the image a few times with a
//! smooth `[1, 5, 10, 10, 5, 1]` kernel, running a short symmetric main
//! filter (4 to 8 taps a side) and expanding back, so the cost per pixel stays
//! about the same at any radius. The result matches libass's to the byte.
//!
//! This module and its submodules are ported from libass and keep its
//! notices. `ass_blur.c`:
//!
//! Copyright (C) 2015 Vabishchevich Nikolay <vabnick@gmail.com>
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
//! `c/blur_template.h`:
//!
//! Copyright (C) 2015-2022 libass contributors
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

mod coeff;
mod filters;
mod plane;
mod resize;
#[cfg(test)]
mod tests;

use coeff::{find_best_method, Method};
use filters::{blur_horz, blur_vert};
use plane::{pack, unpack};
use resize::{expand_horz, expand_vert, shrink_horz, shrink_vert};

/// A blurred A8 bitmap, larger than its source by the blur's spread.
#[derive(Debug, PartialEq, Eq)]
pub struct Blurred {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Position of the top-left pixel relative to the source's (zero or
    /// negative).
    pub left: i32,
    /// Position of the top row relative to the source's (zero or negative).
    pub top: i32,
    /// `width * height` coverage bytes.
    pub data: Vec<u8>,
}

/// How the pixels of a blurred line depend on the ones around them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reach {
    /// How many pixels away one counts at most.
    pub(crate) spread: i32,
    /// How many pixels a picture can be moved by for the same result: it is
    /// halved a few times, and dithered in squares of two.
    pub(crate) period: i32,
}

impl Reach {
    /// The reach of a blur of the variance `r2`.
    pub(crate) fn of(r2: f64) -> Self {
        let method = find_best_method(r2);
        Self {
            spread: spread(&method),
            period: 1 << method.level.clamp(1, 30),
        }
    }
}

/// The most pixels that a picture may have once it is blurred.
const MAX_PIXELS: i64 = i32::MAX as i64 / 4;

/// The rows of blurred pictures are a multiple of this many pixels long, as in
/// libass with AVX2.
const ROW_STEP: i64 = 16;

/// Whether libass blurs a picture of this width and height at all. It leaves
/// larger ones as they are.
pub(crate) fn can_blur((width, height): (i64, i64), r2x: f64, r2y: f64) -> bool {
    let grown = |length: i64, r2: f64| {
        let method = find_best_method(r2);
        let room = ((2 * method.radius as i64 + 9) << method.level) - 5;
        ((length + room) & (-1 << method.level)) - 4
    };
    let row = (grown(width, r2x) + ROW_STEP - 1) & -ROW_STEP;
    row * grown(height, r2y) <= MAX_PIXELS
}

/// How far the picture grows on each side.
fn spread(method: &Method) -> i32 {
    i32::try_from(((method.radius + 4) << method.level) - 4).unwrap_or(i32::MAX)
}

/// Blur a `width * height` A8 bitmap with libass's cascade approximation of
/// a Gaussian of variance `r2x` across and `r2y` down (in pixels squared).
/// Returns the source unchanged (at offset 0) when both variances are at
/// most 0.001, as libass skips such a blur.
#[must_use]
pub fn gaussian_blur(src: &[u8], width: usize, height: usize, r2x: f64, r2y: f64) -> Blurred {
    if (r2x <= 0.001 && r2y <= 0.001) || width == 0 || height == 0 || src.len() < width * height {
        return Blurred {
            width,
            height,
            left: 0,
            top: 0,
            data: src.to_vec(),
        };
    }
    let blur_x = find_best_method(r2x);
    let blur_y = if r2y == r2x {
        blur_x
    } else {
        find_best_method(r2y)
    };

    let mut plane = unpack(&src[..width * height], width, height);
    for _ in 0..blur_y.level {
        plane = shrink_vert(&plane);
    }
    for _ in 0..blur_x.level {
        plane = shrink_horz(&plane);
    }
    plane = blur_horz(&plane, &blur_x.coeff[..blur_x.radius]);
    plane = blur_vert(&plane, &blur_y.coeff[..blur_y.radius]);
    for _ in 0..blur_x.level {
        plane = expand_horz(&plane);
    }
    for _ in 0..blur_y.level {
        plane = expand_vert(&plane);
    }

    Blurred {
        width: plane.width,
        height: plane.height,
        left: -spread(&blur_x),
        top: -spread(&blur_y),
        data: pack(&plane),
    }
}

/// Blur a `width * height` A8 bitmap in place with variance `r2` on both
/// axes, keeping only the window the source covered: whatever spreads past
/// its edges is dropped. Callers leave enough empty margin for the spread.
pub fn gaussian_blur_in_place(data: &mut [u8], width: usize, height: usize, r2: f64) {
    let blurred = gaussian_blur(data, width, height, r2, r2);
    let (dx, dy) = (
        blurred.left.unsigned_abs() as usize,
        blurred.top.unsigned_abs() as usize,
    );
    for (y, row) in data.chunks_exact_mut(width.max(1)).take(height).enumerate() {
        let start = (y + dy) * blurred.width + dx;
        row.copy_from_slice(&blurred.data[start..start + width]);
    }
}
