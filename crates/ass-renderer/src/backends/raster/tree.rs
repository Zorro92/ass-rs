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

use super::fill::{self, Tile};
use super::segment::{Segment, DIAGONAL, DOWN, LEFT};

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

pub(super) struct Output {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Output {
    /// Reuse two stacks. The first child occupies its parent's space and
    /// the second waits on the other stack until the first returns.
    pub fn draw(
        &mut self,
        area: Region,
        lines: &mut Vec<Segment>,
        start: usize,
        other: &mut Vec<Segment>,
        winding: i32,
    ) {
        let [x, y] = area.origin;
        let [w, h] = area.size;
        if x < self.width as i32 && y < self.height as i32 && x + w > 0 && y + h > 0 {
            match &lines[start..] {
                [] => {
                    if winding != 0 {
                        self.solid(area);
                    }
                }
                [line] => {
                    let add = line.has(DIAGONAL | LEFT) == line.has(DOWN);
                    match winding + i32::from(add) {
                        0 => self.half_plane(area, *line, -line.scale),
                        1 => self.half_plane(area, *line, line.scale),
                        _ => self.solid(area),
                    }
                }
                many if w == 16 && h == 16 => self.tile(x, y, &fill::generic(many, winding)),
                _ => {
                    let next = other.len();
                    let (first, second, delta) = if w > h {
                        let (a, b) = area.split::<0>();
                        (
                            a,
                            b,
                            Segment::split::<0>(lines, start, other, a.size[0] << 6),
                        )
                    } else {
                        let (a, b) = area.split::<1>();
                        (
                            a,
                            b,
                            Segment::split::<1>(lines, start, other, a.size[1] << 6),
                        )
                    };
                    self.draw(first, lines, start, other, winding);
                    self.draw(second, other, next, lines, winding + delta);
                }
            }
        }
        lines.truncate(start);
    }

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
            dst[left..left + n].copy_from_slice(&src[skip..skip + n]);
        }
    }

    fn half_plane(&mut self, area: Region, line: Segment, scale: i32) {
        let [x, y] = area.origin;
        let [w, h] = area.size;
        let [a, b] = line.ab.map(i64::from);
        let radius = (a.abs() + b.abs()) << 9;
        let center = (a + b) << 9;
        let visible = |start: i32, size: i32, limit: usize| {
            ((-start).max(0) & !15..size.min((limit as i32).saturating_sub(start))).step_by(16)
        };
        for dy in visible(y, h, self.height) {
            for dx in visible(x, w, self.width) {
                let c = line.c - ((a * i64::from(dx) + b * i64::from(dy)) << 6);
                let distance = center - c;
                if (w == 16 && h == 16) || distance.abs() < radius {
                    self.tile(x + dx, y + dy, &fill::half_plane(line.ab, c, scale));
                } else if (distance < 0) != (scale < 0) {
                    self.solid(Region {
                        origin: [x + dx, y + dy],
                        size: [16, 16],
                    });
                }
            }
        }
    }
}
