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

use wide::{i16x8, u8x16};

use super::segment::{Segment, DIAGONAL, DOWN, LEFT};

pub(super) type Tile = [[u8; 16]; 16];

/// The pixels of a tile's row before they are cut down to a byte.
type Row = [i16x8; 2];

const FULL: i16 = 1024;

struct Plane {
    a: i16,
    b: i16,
    c: i16,
    /// What each pixel of a row is further from the line than the first.
    along: Row,
}

impl Plane {
    #[inline(always)]
    fn new([a, b]: [i32; 2], c: i64, scale: i32) -> Self {
        let scale = i64::from(scale);
        let rescale = |v: i32| ((i64::from(v) * scale + (1 << 49)) >> 50) as i16;
        let c = ((i64::from((c >> 11) as i32) * scale + (1 << 44)) >> 45) as i16;
        let (a, b) = (rescale(a), rescale(b));
        let along = [
            i16x8::new([0, 1, 2, 3, 4, 5, 6, 7]) * a,
            i16x8::new([8, 9, 10, 11, 12, 13, 14, 15]) * a,
        ];
        Self { a, b, c, along }
    }

    /// Average two samples a quarter of the smaller slope apart from the center.
    #[inline(always)]
    fn row(&self, center: i16) -> Row {
        let center = i16x8::splat(center);
        let quarter = i16x8::splat((self.a.abs().min(self.b.abs()) + 2) >> 2);
        let part = |sample: i16x8| sample.max(i16x8::ZERO).min(i16x8::splat(FULL));
        let average = |along: i16x8| {
            let middle = center - along;
            (part(middle - quarter) + part(middle + quarter)) >> 3_i32
        };
        [average(self.along[0]), average(self.along[1])]
    }

    /// A partial row at either end of a trapezoid, from `up` to `down`.
    /// A distance outside i16 already clamps to zero or full coverage,
    /// even at the smallest weight. Saturate before multiplying so that
    /// the inner loop can use the high half of a signed 16-bit product.
    #[inline(always)]
    fn border(&self, row: &mut Row, up: i32, down: i32) {
        let size = down - up;
        let a = i32::from(self.a.abs());
        let b = i32::from(self.b);
        let weight = (1024 + (size << 4) - a).min(1024) << 3;
        let dc = (a.min((b.abs() * size) >> 6) + 2) >> 2;
        let base = (b * (up + down)) >> 7;
        let offset = |v: i32| i16x8::splat((size - ((v * weight) >> 16)) as i16);
        let (lo, hi) = (offset(base + dc), offset(base - dc));
        let (limit, weight) = (i16x8::splat((2 * size) as i16), i16x8::splat(weight as i16));
        let part = |distance: i16x8| distance.max(i16x8::ZERO).min(limit);
        for (pixels, &along) in row.iter_mut().zip(&self.along) {
            let c = i16x8::splat(self.c).saturating_sub(along);
            let cw = i16x8::mul_keep_high(c, weight);
            *pixels += part(cw + lo) + part(cw + hi);
        }
    }

    fn trapezoid(mut self, rows: &mut [Row; 16], top: i32, bottom: i32) {
        let mut first = (top >> 6) as usize;
        let last = (bottom >> 6) as usize;
        let (up, down) = (top & 63, bottom & 63);
        self.c = self
            .c
            .wrapping_sub(self.a >> 1)
            .wrapping_sub(self.b * first as i16);
        if up != 0 {
            if first == last {
                self.border(&mut rows[first], up, down);
                return;
            }
            self.border(&mut rows[first], up, 64);
            first += 1;
            self.c = self.c.wrapping_sub(self.b);
        }
        let base = FULL / 2 - (self.b >> 1);
        for row in &mut rows[first..last] {
            let values = self.row(self.c.wrapping_add(base));
            row[0] += values[0];
            row[1] += values[1];
            self.c = self.c.wrapping_sub(self.b);
        }
        if down != 0 {
            self.border(&mut rows[last], 0, down);
        }
    }
}

pub(super) fn half_plane(ab: [i32; 2], c: i64, scale: i32) -> Tile {
    let plane = Plane::new(ab, c, scale);
    let mut center = plane.c.wrapping_add(FULL / 2 - ((plane.a + plane.b) >> 1));
    let mut tile = [[0; 16]; 16];
    for pixels in &mut tile {
        let [left, right] = plane.row(center);
        *pixels = u8x16::narrow_i16x8(left, right).to_array();
        center = center.wrapping_sub(plane.b);
    }
    tile
}

/// Accumulate trapezoids and the winding changes at the left edge separately.
pub(super) fn generic(lines: impl Iterator<Item = Segment>, winding: i32) -> Tile {
    let mut rows = [[i16x8::ZERO; 2]; 16];
    let mut delta = [0i16; 18];
    for line in lines {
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
            Plane::new(line.ab, line.c, line.scale).trapezoid(&mut rows, top, bottom);
        }
    }
    let mut cur = (winding as i16) << 8;
    let mut tile = [[0; 16]; 16];
    for ((pixels, [left, right]), &change) in tile.iter_mut().zip(rows).zip(&delta) {
        cur = cur.wrapping_add(change);
        let covered = |row: i16x8| (row + cur).abs();
        *pixels = u8x16::narrow_i16x8(covered(left), covered(right)).to_array();
    }
    tile
}
