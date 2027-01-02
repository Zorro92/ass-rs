//! Half-plane tiles from libass's `c/rasterizer_template.h`.
//!
//! Copyright (C) 2014-2022 libass contributors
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

use super::{sum_within, tile, Plane, Tile, FULL};
use crate::backends::lanes::{self, words, words_mut, Block, Lanes, Work, BLOCK};

impl<L: Lanes> Plane<L> {
    /// Advance the two samples by one row at a time across a whole tile.
    #[inline(always)]
    pub fn half(&self, c: i16) -> Tile {
        let Self { lanes, a, b, .. } = *self;
        let center = c.wrapping_add(FULL / 2 - ((a + b) >> 1));
        let quarter = lanes.splat((a.abs().min(b.abs()) + 2) >> 2);
        let mut rows = [Block::ZERO; 16];
        for (i, &along) in words::<L>(&self.along).iter().enumerate() {
            let middle = lanes.sub(lanes.splat(center), along);
            let mut lo = lanes.sub(middle, quarter);
            let mut hi = lanes.add(middle, quarter);
            for row in words_mut::<L>(&mut rows).chunks_exact_mut(BLOCK / L::COUNT) {
                let sum = sum_within(lanes, [lo, hi], lanes.splat(FULL));
                row[i] = lanes.shift_right::<3>(sum);
                lo = lanes.sub(lo, lanes.splat(b));
                hi = lanes.sub(hi, lanes.splat(b));
            }
        }
        tile(lanes, &rows)
    }
}

/// The pixels on one side of a line.
struct HalfPlane {
    /// Normal to the line.
    ab: [i32; 2],
    /// Constant of the line equation at the tile corner.
    c: i64,
    /// Signed scale selecting the covered side.
    scale: i32,
}

impl Work for HalfPlane {
    type Output = Tile;

    #[inline(always)]
    fn run<L: Lanes>(self, lanes: L) -> Tile {
        let plane = Plane::new(lanes, self.ab, self.c, self.scale);
        plane.half(plane.c)
    }
}

/// Fill one tile when its coverage is combined with another side.
pub fn half_plane(ab: [i32; 2], c: i64, scale: i32) -> Tile {
    lanes::run(HalfPlane { ab, c, scale })
}
