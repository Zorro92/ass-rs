//! Integer antialiasing from libass's `c/rasterizer_template.h`.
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

use bytemuck::cast_slice_mut;

use super::segment::{Segment, DIAGONAL, DOWN, LEFT};
use crate::backends::lanes::{self, words, words_mut, Block, Lanes, Work, BLOCK};

pub(super) type Tile = [[u8; 16]; 16];

const FULL: i16 = 1024;

/// How far right each pixel of a row is.
const PLACES: [Block; 1] = [Block([
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
])];

/// A line, and how far from it the pixels of a tile are.
struct Plane<L> {
    lanes: L,
    a: i16,
    b: i16,
    c: i16,
    /// What each pixel of a row is further from the line than the first.
    along: [Block; 1],
}

impl<L: Lanes> Plane<L> {
    #[inline(always)]
    fn new(lanes: L, [a, b]: [i32; 2], c: i64, scale: i32) -> Self {
        let scale = i64::from(scale);
        let rescale = |v: i32| ((i64::from(v) * scale + (1 << 49)) >> 50) as i16;
        let c = ((i64::from((c >> 11) as i32) * scale + (1 << 44)) >> 45) as i16;
        let (a, b) = (rescale(a), rescale(b));
        let mut along = PLACES;
        for place in words_mut::<L>(&mut along) {
            *place = lanes.mul(*place, lanes.splat(a));
        }
        Self {
            lanes,
            a,
            b,
            c,
            along,
        }
    }

    /// Add a row to `pixels`, or overwrite them if `IS_NEW`: the mean of two
    /// samples a quarter of the smaller slope apart from the center.
    #[inline(always)]
    fn row<const IS_NEW: bool>(&self, pixels: &mut [L::Words], center: i16) {
        let Self { lanes, a, b, .. } = *self;
        let quarter = lanes.splat((a.abs().min(b.abs()) + 2) >> 2);
        let full = lanes.splat(FULL);
        for (pixels, &along) in pixels.iter_mut().zip(words::<L>(&self.along)) {
            let middle = lanes.sub(lanes.splat(center), along);
            let samples = [lanes.sub(middle, quarter), lanes.add(middle, quarter)];
            let mean = lanes.shift_right::<3>(sum_within(lanes, samples, full));
            *pixels = if IS_NEW {
                mean
            } else {
                lanes.add(*pixels, mean)
            };
        }
    }

    /// Add a partial row at either end of a trapezoid, from `up` to `down`.
    /// A distance outside i16 already clamps to zero or full coverage,
    /// even at the smallest weight. Saturate before multiplying so that
    /// the inner loop can use the high half of a signed 16-bit product.
    #[inline(always)]
    fn border(&self, row: &mut [L::Words], up: i32, down: i32) {
        let lanes = self.lanes;
        let size = down - up;
        let a = i32::from(self.a.abs());
        let b = i32::from(self.b);
        let weight = (1024 + (size << 4) - a).min(1024) << 3;
        let dc = (a.min((b.abs() * size) >> 6) + 2) >> 2;
        let base = (b * (up + down)) >> 7;
        let offset = |v: i32| lanes.splat((size - ((v * weight) >> 16)) as i16);
        let (lo, hi) = (offset(base + dc), offset(base - dc));
        let limit = lanes.splat((2 * size) as i16);
        for (pixels, &along) in row.iter_mut().zip(words::<L>(&self.along)) {
            let c = lanes.saturating_sub(lanes.splat(self.c), along);
            let cw = lanes.mul_high(c, lanes.splat(weight as i16));
            let covered = sum_within(lanes, [lanes.add(cw, lo), lanes.add(cw, hi)], limit);
            *pixels = lanes.add(*pixels, covered);
        }
    }

    #[inline(always)]
    fn trapezoid(mut self, rows: &mut [Block; 16], top: i32, bottom: i32) {
        let mut rows = words_mut::<L>(rows).chunks_exact_mut(BLOCK / L::COUNT);
        let first = (top >> 6) as usize;
        let last = (bottom >> 6) as usize;
        let (up, down) = (top & 63, bottom & 63);
        self.c = self
            .c
            .wrapping_sub(self.a >> 1)
            .wrapping_sub(self.b * first as i16);
        let mut rows = rows.by_ref().skip(first);
        let mut whole = last - first;
        if up != 0 {
            let Some(row) = rows.next() else { return };
            if whole == 0 {
                return self.border(row, up, down);
            }
            self.border(row, up, 64);
            self.c = self.c.wrapping_sub(self.b);
            whole -= 1;
        }
        let base = FULL / 2 - (self.b >> 1);
        for row in rows.by_ref().take(whole) {
            self.row::<false>(row, self.c.wrapping_add(base));
            self.c = self.c.wrapping_sub(self.b);
        }
        if down != 0 {
            if let Some(row) = rows.next() {
                self.border(row, 0, down);
            }
        }
    }
}

/// The sum of two numbers once each is cut to zero up to `limit`.
#[inline(always)]
fn sum_within<L: Lanes>(lanes: L, [a, b]: [L::Words; 2], limit: L::Words) -> L::Words {
    let zero = lanes.splat(0);
    lanes.add(
        lanes.min(lanes.max(a, zero), limit),
        lanes.min(lanes.max(b, zero), limit),
    )
}

/// The closest bytes to the numbers in `rows`.
#[inline(always)]
fn tile<L: Lanes>(lanes: L, rows: &[Block; 16]) -> Tile {
    let mut tile = [[0; 16]; 16];
    let bytes = cast_slice_mut::<_, L::Bytes>(&mut tile);
    for (bytes, pair) in bytes.iter_mut().zip(words::<L>(rows).chunks_exact(2)) {
        *bytes = lanes.narrow(pair[0], pair[1]);
    }
    tile
}

/// The pixels on one side of a line.
struct HalfPlane {
    ab: [i32; 2],
    c: i64,
    scale: i32,
}

impl Work for HalfPlane {
    type Output = Tile;

    #[inline(always)]
    fn run<L: Lanes>(self, lanes: L) -> Tile {
        let plane = Plane::new(lanes, self.ab, self.c, self.scale);
        let mut center = plane.c.wrapping_add(FULL / 2 - ((plane.a + plane.b) >> 1));
        let mut rows = [Block::ZERO; 16];
        for row in words_mut::<L>(&mut rows).chunks_exact_mut(BLOCK / L::COUNT) {
            plane.row::<true>(row, center);
            center = center.wrapping_sub(plane.b);
        }
        tile(lanes, &rows)
    }
}

pub(super) fn half_plane(ab: [i32; 2], c: i64, scale: i32) -> Tile {
    lanes::run(HalfPlane { ab, c, scale })
}

/// The pixels between `lines` and the left edge, where the `winding` starts.
struct Lines<I> {
    lines: I,
    winding: i32,
}

impl<I: Iterator<Item = Segment>> Work for Lines<I> {
    type Output = Tile;

    /// Accumulate trapezoids and the winding changes at the left edge separately.
    #[inline(always)]
    fn run<L: Lanes>(self, lanes: L) -> Tile {
        let mut rows = [Block::ZERO; 16];
        let mut delta = [0i16; 18];
        for line in self.lines {
            let mut up = if line.has(DOWN) { 4 } else { 0 };
            let mut down = up;
            if line.min[0] == 0 && line.has(LEFT) {
                down ^= 4;
            }
            if line.has(DIAGONAL) {
                core::mem::swap(&mut up, &mut down);
            }
            let (top, bottom) = (line.min[1], line.max[1]);
            for (y, d) in [(top, -up), (bottom, down)] {
                let index = (y >> 6) as usize;
                let pos = (y & 63) as i16;
                delta[index] = delta[index].wrapping_add(d * (64 - pos));
                delta[index + 1] = delta[index + 1].wrapping_add(d * pos);
            }
            if top != bottom {
                let plane = Plane::new(lanes, line.ab, line.c, line.scale);
                plane.trapezoid(&mut rows, top, bottom);
            }
        }
        let mut cur = (self.winding as i16) << 8;
        for (row, change) in rows.iter_mut().zip(delta) {
            cur = cur.wrapping_add(change);
            for pixels in words_mut::<L>(core::slice::from_mut(row)) {
                *pixels = lanes.abs(lanes.add(*pixels, lanes.splat(cur)));
            }
        }
        tile(lanes, &rows)
    }
}

pub(super) fn generic(lines: impl Iterator<Item = Segment>, winding: i32) -> Tile {
    lanes::run(Lines { lines, winding })
}
