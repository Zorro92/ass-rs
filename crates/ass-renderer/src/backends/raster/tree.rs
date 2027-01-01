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
use super::segment::{split, Segment, Sides, DIAGONAL, DOWN, LEFT};

/// A rectangle of whole tiles relative to the requested output.
#[derive(Clone, Copy)]
pub(super) struct Region {
    pub origin: [i32; 2],
    /// Its corner in the coordinates of the lines.
    pub corner: [i32; 2],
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
        second.corner[AXIS] += step << 6;
        (first, second)
    }
}

/// What a side covers of an area.
enum Cover {
    Nothing,
    Everything,
    /// What is on one side of a line, which the sign of the scale gives.
    HalfPlane(Segment, i32),
    Lines,
}

/// One side of a shape in an area.
struct Side<'a> {
    cover: Cover,
    /// All lines of the shape.
    lines: &'a [Segment],
    /// Those of this side in the area.
    list: &'a [u32],
    area: Region,
    winding: i32,
}

impl<'a> Side<'a> {
    fn new(lines: &'a [Segment], list: &'a [u32], area: Region, winding: i32) -> Self {
        let mut side = Self {
            cover: Cover::Lines,
            lines,
            list,
            area,
            winding,
        };
        side.cover = match list {
            [] if winding == 0 => Cover::Nothing,
            [] => Cover::Everything,
            &[line] => {
                let line = side.line(line);
                let add = line.has(DIAGONAL | LEFT) == line.has(DOWN);
                match winding + i32::from(add) {
                    0 => Cover::HalfPlane(line, -line.scale),
                    1 => Cover::HalfPlane(line, line.scale),
                    _ => Cover::Everything,
                }
            }
            _ => Cover::Lines,
        };
        side
    }

    /// A line in coordinates from the corner of the area.
    fn line(&self, line: u32) -> Segment {
        let mut line = self.lines[line as usize];
        line.translate(self.area.corner);
        line
    }

    /// The pixels if the area is a tile.
    fn tile(&self) -> Tile {
        match &self.cover {
            Cover::Nothing => [[0; 16]; 16],
            Cover::Everything => [[255; 16]; 16],
            Cover::HalfPlane(line, scale) => fill::half_plane(line.ab, line.c, *scale),
            Cover::Lines => {
                fill::generic(self.list.iter().map(|&line| self.line(line)), self.winding)
            }
        }
    }
}

pub(super) struct Output {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Output {
    /// Draw what either of the `sides` covers of the `area`. Their lines are those
    /// that `list` has from `first` on.
    ///
    /// Reuse two stacks. The first child occupies its parent's space and
    /// the second waits on the other stack until the first returns. The parts
    /// that lines are cut to are dropped once both are drawn.
    pub fn draw(
        &mut self,
        lines: &mut Vec<Segment>,
        area: Region,
        (list, first): (&mut Vec<u32>, usize),
        sides: Sides,
        other: &mut Vec<u32>,
    ) {
        let [x, y] = area.origin;
        let [w, h] = area.size;
        if x < self.width as i32 && y < self.height as i32 && x + w > 0 && y + h > 0 {
            let lists = [&list[first..sides.second], &list[sides.second..]];
            let [a, b] = [0, 1].map(|n| Side::new(lines, lists[n], area, sides.winding[n]));
            let is_tile = w == 16 && h == 16;
            match (&a.cover, &b.cover) {
                (Cover::Everything, _) | (_, Cover::Everything) => {
                    self.solid(area.origin, area.size);
                }
                (Cover::Nothing, Cover::Nothing) => {}
                (Cover::HalfPlane(line, scale), Cover::Nothing)
                | (Cover::Nothing, Cover::HalfPlane(line, scale)) => {
                    self.half_plane(area, line, *scale);
                }
                (_, Cover::Nothing) if is_tile => self.tile(x, y, &a.tile()),
                (Cover::Nothing, _) if is_tile => self.tile(x, y, &b.tile()),
                _ if is_tile => {
                    let (mut tile, under) = (a.tile(), b.tile());
                    let pixels = tile.as_flattened_mut().iter_mut();
                    for (pixel, &other) in pixels.zip(under.as_flattened()) {
                        *pixel = other.max(*pixel);
                    }
                    self.tile(x, y, &tile);
                }
                _ => {
                    let (count, next) = (lines.len(), other.len());
                    let whole = (&mut *list, first);
                    let (before, after, (near, far)) = if w > h {
                        let (before, after) = area.split::<0>();
                        let cut = (after.corner[0], area.corner[1]);
                        (before, after, split::<0>(lines, whole, sides, other, cut))
                    } else {
                        let (before, after) = area.split::<1>();
                        let cut = (after.corner[1], area.corner[0]);
                        (before, after, split::<1>(lines, whole, sides, other, cut))
                    };
                    self.draw(lines, before, (list, first), near, other);
                    self.draw(lines, after, (other, next), far, list);
                    lines.truncate(count);
                }
            }
        }
        list.truncate(first);
    }

    #[inline(never)]
    fn solid(&mut self, [x, y]: [i32; 2], [w, h]: [i32; 2]) {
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
                self.solid([x + start, y + dy], [end - start, 16]);
            }
        }
    }
}
