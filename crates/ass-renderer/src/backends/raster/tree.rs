//! Recursive tile splitting and half-plane selection from libass's
//! `ass_rasterizer.c`.
//!
//! Copyright (C) 2014 Vabishchevich Nikolay <vabnick@gmail.com>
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

use core::ops::Range;

use super::fill::{self, Tile};
use super::segment::{Segment, Sides, DIAGONAL, DOWN, LEFT};

/// A rectangle of whole tiles relative to the requested output.
#[derive(Clone, Copy)]
pub(super) struct Region {
    pub origin: [i32; 2],
    pub size: [i32; 2],
}

impl Region {
    fn split<const AXIS: usize>(self) -> (Self, Self) {
        let mut first = self;
        let mut second = self;
        let step = 1 << (self.size[AXIS] - 1).ilog2();
        first.size[AXIS] = step;
        second.size[AXIS] -= step;
        second.origin[AXIS] += step;
        (first, second)
    }
}

/// What a side covers of an area.
#[derive(Clone, Copy)]
enum Cover<'a> {
    Nothing,
    Everything,
    /// What is on one side of a line, which the sign of the scale gives.
    HalfPlane(&'a Segment, i32),
    Lines,
}

impl<'a> Cover<'a> {
    fn of(lines: &'a [Segment], winding: i32) -> Self {
        match lines {
            [] if winding == 0 => Self::Nothing,
            [] => Self::Everything,
            [line] => {
                let add = line.has(DIAGONAL | LEFT) == line.has(DOWN);
                match winding + i32::from(add) {
                    0 => Self::HalfPlane(line, -line.scale),
                    1 => Self::HalfPlane(line, line.scale),
                    _ => Self::Everything,
                }
            }
            _ => Self::Lines,
        }
    }

    /// The pixels of a tile, which has these `lines` and this `winding`.
    fn tile(&self, lines: &[Segment], winding: i32) -> Tile {
        match self {
            Self::Nothing => [[0; 16]; 16],
            Self::Everything => [[255; 16]; 16],
            Self::HalfPlane(line, scale) => fill::half_plane(line.ab, line.c, *scale),
            Self::Lines => fill::generic(lines, winding),
        }
    }
}

pub(super) struct Output {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Output {
    /// Draw what either of the `sides` covers of the `area`.
    ///
    /// Reuse two stacks. The first child occupies its parent's space and
    /// the second waits on the other stack until the first returns.
    pub fn draw(
        &mut self,
        area: Region,
        lines: &mut Vec<Segment>,
        start: usize,
        sides: Sides,
        other: &mut Vec<Segment>,
    ) {
        let [x, y] = area.origin;
        let [w, h] = area.size;
        if x < self.width as i32 && y < self.height as i32 && x + w > 0 && y + h > 0 {
            let first = &lines[start..sides.second];
            let second = &lines[sides.second..];
            let covers = [
                Cover::of(first, sides.winding[0]),
                Cover::of(second, sides.winding[1]),
            ];
            match covers {
                [Cover::Everything, _] | [_, Cover::Everything] => self.solid(area),
                [Cover::Nothing, Cover::Nothing] => {}
                [Cover::HalfPlane(line, scale), Cover::Nothing]
                | [Cover::Nothing, Cover::HalfPlane(line, scale)] => {
                    self.half_plane(area, line, scale);
                }
                [a, Cover::Nothing] if w == 16 && h == 16 => {
                    self.tile(x, y, &a.tile(first, sides.winding[0]));
                }
                [Cover::Nothing, b] if w == 16 && h == 16 => {
                    self.tile(x, y, &b.tile(second, sides.winding[1]));
                }
                [a, b] if w == 16 && h == 16 => {
                    let mut tile = a.tile(first, sides.winding[0]);
                    let under = b.tile(second, sides.winding[1]);
                    let pixels = tile.as_flattened_mut().iter_mut();
                    for (pixel, &other) in pixels.zip(under.as_flattened()) {
                        *pixel = other.max(*pixel);
                    }
                    self.tile(x, y, &tile);
                }
                _ => {
                    let next = other.len();
                    let (first, second, (near, far)) = if w > h {
                        let (a, b) = area.split::<0>();
                        let at = a.size[0] << 6;
                        (a, b, Segment::split::<0>(lines, start, sides, other, at))
                    } else {
                        let (a, b) = area.split::<1>();
                        let at = a.size[1] << 6;
                        (a, b, Segment::split::<1>(lines, start, sides, other, at))
                    };
                    self.draw(first, lines, start, near, other);
                    self.draw(second, other, next, far, lines);
                }
            }
        }
        lines.truncate(start);
    }

    #[inline(never)]
    fn solid(&mut self, area: Region) {
        let [x, y] = area.origin;
        let [w, h] = area.size;
        let left = x.max(0) as usize;
        let right = ((x + w) as usize).min(self.width);
        for row in y.max(0) as usize..((y + h) as usize).min(self.height) {
            let base = row * self.width;
            self.data[base + left..base + right].fill(255);
        }
    }

    fn tile(&mut self, x: i32, y: i32, tile: &Tile) {
        let left = x.max(0) as usize;
        let skip = (-x).max(0) as usize;
        let n = (16 - skip).min(self.width - left);
        let top = y.max(0) as usize;
        let rows = self.data[top * self.width..].chunks_exact_mut(self.width);
        for (dst, src) in rows.zip(tile.iter().skip((-y).max(0) as usize)) {
            let dst = &mut dst[left..left + n];
            if let Ok(dst) = <&mut [u8; 16]>::try_from(&mut *dst) {
                *dst = *src;
            } else {
                dst.copy_from_slice(&src[skip..skip + n]);
            }
        }
    }

    /// Draw what is on one side of a line. The full tiles next to each other are
    /// filled at once.
    #[inline(never)]
    fn half_plane(&mut self, area: Region, line: &Segment, scale: i32) {
        let [x, y] = area.origin;
        let [w, h] = area.size;
        let [a, b] = line.ab.map(i64::from);
        let radius = (a.abs() + b.abs()) << 9;
        let center = (a + b) << 9;
        let visible = |start: i32, size: i32, limit: usize| {
            ((-start).max(0) & !15..size.min((limit as i32).saturating_sub(start))).step_by(16)
        };
        for dy in visible(y, h, self.height) {
            let mut solid: Option<Range<i32>> = None;
            for dx in visible(x, w, self.width) {
                let c = line.c - ((a * i64::from(dx) + b * i64::from(dy)) << 6);
                let distance = center - c;
                if (w == 16 && h == 16) || distance.abs() < radius {
                    self.tile(x + dx, y + dy, &fill::half_plane(line.ab, c, scale));
                } else if (distance < 0) != (scale < 0) {
                    solid.get_or_insert(dx..dx).end = dx + 16;
                }
            }
            if let Some(Range { start, end }) = solid {
                self.solid(Region {
                    origin: [x + start, y + dy],
                    size: [end - start, 16],
                });
            }
        }
    }
}
