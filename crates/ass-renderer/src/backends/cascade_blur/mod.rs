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

use crate::cache::KeptBytes;
use coeff::Method;
use filters::{blur_horz, blur_vert};
use plane::Planes;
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
        let method = Method::of(r2);
        Self {
            spread: method.spread(),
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
    let row = (Method::of(r2x).grown(width) + ROW_STEP - 1) & -ROW_STEP;
    row * Method::of(r2y).grown(height) <= MAX_PIXELS
}

/// Blur a `width * height` A8 bitmap with libass's cascade approximation of
/// a Gaussian of variance `r2x` across and `r2y` down (in pixels squared).
/// Returns the source unchanged (at offset 0) when both variances are at
/// most 0.001, as libass skips such a blur.
#[must_use]
pub fn gaussian_blur(src: &[u8], width: usize, height: usize, r2x: f64, r2y: f64) -> Blurred {
    BlurMemory::default().blur(src, (width, height), r2x, r2y)
}

/// The memory that blurs work in, for the next ones to use again.
#[derive(Default)]
pub(crate) struct BlurMemory {
    planes: Planes,
    /// Whether anything was blurred since [`Self::drop_unused`].
    is_used: bool,
}

impl BlurMemory {
    /// [`gaussian_blur`] in this memory.
    pub(crate) fn blur(
        &mut self,
        src: &[u8],
        (width, height): (usize, usize),
        r2x: f64,
        r2y: f64,
    ) -> Blurred {
        let is_empty = width == 0 || height == 0 || src.len() < width * height;
        if (r2x <= 0.001 && r2y <= 0.001) || is_empty {
            return Blurred {
                width,
                height,
                left: 0,
                top: 0,
                data: src.to_vec(),
            };
        }
        let [blur_x, blur_y] = [r2x, r2y].map(Method::of);
        let weights_x = blur_x.weights(r2x);
        let weights_y = if r2y == r2x {
            weights_x
        } else {
            blur_y.weights(r2y)
        };

        self.is_used = true;
        let planes = &mut self.planes;
        planes.unpack(src, width, height);
        for _ in 0..blur_y.level {
            shrink_vert(planes);
        }
        for _ in 0..blur_x.level {
            shrink_horz(planes);
        }
        blur_horz(planes, &weights_x[..blur_x.radius]);
        blur_vert(planes, &weights_y[..blur_y.radius]);
        for _ in 0..blur_x.level {
            expand_horz(planes);
        }
        for _ in 0..blur_y.level {
            expand_vert(planes);
        }

        Blurred {
            width: planes.current.width,
            height: planes.current.height,
            left: -blur_x.spread(),
            top: -blur_y.spread(),
            data: planes.pack(),
        }
    }

    /// The bytes that are kept for the next blurs.
    pub(crate) fn kept_bytes(&self) -> KeptBytes {
        let all = self.planes.kept_bytes();
        KeptBytes {
            all,
            used: if self.is_used { all } else { 0 },
        }
    }

    /// Give the memory back if nothing was blurred since the last time.
    pub(crate) fn drop_unused(&mut self) {
        if !core::mem::take(&mut self.is_used) {
            *self = Self::default();
        }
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
