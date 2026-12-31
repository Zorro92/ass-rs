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

use super::segment::{Segment, DIAGONAL, DOWN, LEFT};

pub(super) type Tile = [[u8; 16]; 16];
const FULL: i16 = 1024;

struct Plane {
    a: i16,
    b: i16,
    c: i16,
    /// What each pixel of a row is further from the line than the first.
    along: [i16; 16],
}

impl Plane {
    fn new([a, b]: [i32; 2], c: i64, scale: i32) -> Self {
        let scale = i64::from(scale);
        let rescale = |v: i32| ((i64::from(v) * scale + (1 << 49)) >> 50) as i16;
        let c = ((i64::from((c >> 11) as i32) * scale + (1 << 44)) >> 45) as i16;
        let (a, b) = (rescale(a), rescale(b));
        Self {
            a,
            b,
            c,
            along: core::array::from_fn(|x| a.wrapping_mul(x as i16)),
        }
    }

    /// Average two samples a quarter of the smaller slope apart from the center.
    fn row(&self, center: i16) -> [i16; 16] {
        let d = (self.a.abs().min(self.b.abs()) + 2) >> 2;
        self.along.map(|along| {
            let t = center.wrapping_sub(along);
            let lo = t.wrapping_sub(d).clamp(0, FULL);
            let hi = t.wrapping_add(d).clamp(0, FULL);
            (hi + lo) >> 3
        })
    }

    /// A partial row at either end of a trapezoid, from `up` to `down`.
    /// A distance outside i16 already clamps to zero or full coverage,
    /// even at the smallest weight. Saturate before multiplying so that
    /// the inner loop can use the high half of a signed 16-bit product.
    fn border(&self, row: &mut [i16; 16], up: i32, down: i32) {
        let size = down - up;
        let a = i32::from(self.a.abs());
        let b = i32::from(self.b);
        let weight = (1024 + (size << 4) - a).min(1024) << 3;
        let dc = (a.min((b.abs() * size) >> 6) + 2) >> 2;
        let base = (b * (up + down)) >> 7;
        let offset = |v: i32| size - ((v * weight) >> 16);
        let lo = offset(base + dc) as i16;
        let hi = offset(base - dc) as i16;
        let limit = (2 * size) as i16;
        let weight = weight as i16;
        let part = |distance: i16| distance.max(0).min(limit);
        for (pixel, &along) in row.iter_mut().zip(&self.along) {
            let c = self.c.saturating_sub(along);
            let cw = ((i32::from(c) * i32::from(weight)) >> 16) as i16;
            *pixel = pixel.wrapping_add(part(cw + lo) + part(cw + hi));
        }
    }

    fn trapezoid(mut self, rows: &mut [[i16; 16]; 16], top: i32, bottom: i32) {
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
            for (pixel, value) in row.iter_mut().zip(values) {
                *pixel = pixel.wrapping_add(value);
            }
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
    core::array::from_fn(|_| {
        let row = plane.row(center);
        center = center.wrapping_sub(plane.b);
        row.map(|v| v.min(255) as u8)
    })
}

/// Accumulate trapezoids and the winding changes at the left edge separately.
pub(super) fn generic(lines: &[Segment], winding: i32) -> Tile {
    let mut rows = [[0i16; 16]; 16];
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
    core::array::from_fn(|y| {
        cur = cur.wrapping_add(delta[y]);
        rows[y].map(|v| v.wrapping_add(cur).wrapping_abs().min(255) as u8)
    })
}
