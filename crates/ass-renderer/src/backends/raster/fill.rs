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

    /// Add the partial ends and the whole rows between them.
    #[inline(always)]
    fn trapezoid(mut self, rows: &mut [Block; 16], top: usize, bottom: usize) {
        let first = top >> 6;
        let last = bottom >> 6;
        let (up, down) = ((top & 63) as i32, (bottom & 63) as i32);
        self.c = self
            .c
            .wrapping_sub(self.a >> 1)
            .wrapping_sub(self.b * first as i16);
        if first == last {
            return self.border(words_mut::<L>(&mut rows[first..=first]), up, down);
        }
        let mut whole = &mut rows[first..last];
        if up != 0 {
            let (head, rest) = whole.split_at_mut(1);
            self.border(words_mut::<L>(head), up, 64);
            self.c = self.c.wrapping_sub(self.b);
            whole = rest;
        }
        let base = FULL / 2 - (self.b >> 1);
        for row in whole {
            self.row::<false>(
                words_mut::<L>(core::slice::from_mut(row)),
                self.c.wrapping_add(base),
            );
            self.c = self.c.wrapping_sub(self.b);
        }
        if down != 0 {
            self.border(words_mut::<L>(&mut rows[last..=last]), 0, down);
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

/// Bottom of each row in 64ths of a pixel.
const ENDS: [Block; 1] = [Block([
    64, 128, 192, 256, 320, 384, 448, 512, 576, 640, 704, 768, 832, 896, 960, 1024,
])];

/// Each endpoint changes the winding below it by one turn. Count the
/// 64ths below it in every row at once. An endpoint at the bottom of
/// the tile contributes nothing, as does an inactive endpoint.
#[inline(always)]
fn add_winding<L: Lanes>(lanes: L, winding: &mut [Block; 1], line: Segment) {
    let (top, bottom) = (line.min[1], line.max[1]);
    let mut up = line.has(DOWN);
    let mut down = up;
    if line.min[0] == 0 && line.has(LEFT) {
        down = !down;
        if line.has(DIAGONAL) {
            core::mem::swap(&mut up, &mut down);
        }
    }
    if up || down {
        let start = if up { top } else { 1024 };
        let end = if down { bottom } else { 1024 };
        for (bias, &y) in words_mut::<L>(winding).iter_mut().zip(words::<L>(&ENDS)) {
            let below = |v| {
                lanes.min(
                    lanes.max(lanes.sub(y, lanes.splat(v as i16)), lanes.splat(0)),
                    lanes.splat(64),
                )
            };
            let change = lanes.sub(below(end), below(start));
            *bias = lanes.add(*bias, lanes.shift_left::<2>(change));
        }
    }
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
        let mut winding = [Block([(self.winding as u16) << 8; 16])];
        for line in self.lines {
            let (top, bottom) = (line.min[1], line.max[1]);
            add_winding(lanes, &mut winding, line);
            if top != bottom {
                let plane = Plane::new(lanes, line.ab, line.c, line.scale);
                plane.trapezoid(&mut rows, top as usize, bottom as usize);
            }
        }
        for (row, cur) in rows.iter_mut().zip(winding[0].0) {
            let cur = cur as i16;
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

/// Cross the left edge in both directions and wrap the winding repeatedly.
#[test]
fn winding_at_tile_edges_agrees_with_eight_lanes() {
    use crate::backends::lanes::Eight;

    let lines = [
        ((0, 63), (1024, 64)),
        ((1024, 65), (0, 64)),
        ((0, 1024), (1024, 0)),
        ((1024, 1024), (0, 1024)),
    ]
    .map(|(a, b)| Segment::new(a, b).unwrap());
    for count in [1, 2, 3, 4, 1025] {
        let lines = lines.into_iter().cycle().take(count);
        let expected = Lines {
            lines: lines.clone(),
            winding: -1,
        }
        .run(Eight);
        assert_eq!(generic(lines, -1), expected);
    }
}
