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
use super::output::Output;
use super::segment::{Segment, Sides, DIAGONAL, DOWN, LEFT};

/// A rectangle of whole tiles relative to the requested output.
#[derive(Clone, Copy)]
pub(super) struct Region {
    pub origin: [i32; 2],
    /// Its corner in the coordinates of the lines.
    pub corner: [i32; 2],
    pub size: [i32; 2],
}

impl Region {
    /// Divide at the largest power of two below this extent.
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
    /// Classify the coverage from the number of edges and winding.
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
        if x < self.width as i32
            && y < self.height as i32
            && x + w > 0
            && y + h > 0
            && !self.paint(lines, area, list, first, sides)
        {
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
        list.truncate(first);
    }

    /// Draw a region if its coverage is already known or it is one tile.
    #[inline(always)]
    fn paint(
        &mut self,
        lines: &[Segment],
        area: Region,
        list: &[u32],
        first: usize,
        sides: Sides,
    ) -> bool {
        let [x, y] = area.origin;
        let is_tile = area.size == [16, 16];
        let a = Side::new(lines, &list[first..sides.second], area, sides.winding[0]);
        if sides.second == list.len() && sides.winding[1] == 0 {
            match &a.cover {
                Cover::Everything => self.solid(area.origin, area.size),
                Cover::Nothing => {}
                Cover::HalfPlane(line, scale) => self.half_plane(area, line, *scale),
                Cover::Lines if is_tile => self.tile(x, y, &a.tile()),
                Cover::Lines => return false,
            }
            return true;
        }
        let b = Side::new(lines, &list[sides.second..], area, sides.winding[1]);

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
            _ => return false,
        }
        true
    }
}

/// Split the `lines` that `list` has from `first` on along X (axis 0) or Y (axis
/// 1), of both sides. Those of the first half take the place of the split ones,
/// and those of the second one go to `other`. The cut is `at` this place, in an
/// area that starts at `start` on the other axis.
fn split<const AXIS: usize>(
    lines: &mut Vec<Segment>,
    (list, first): (&mut Vec<u32>, usize),
    sides: Sides,
    other: &mut Vec<u32>,
    (at, start): (i32, i32),
) -> (Sides, Sides) {
    let end = list.len();
    other.reserve(list.len() - first);
    let (mut before, mut after) = (sides, sides);
    let mut write = first;
    let cut = (at, start);
    partition::<AXIS>(
        lines,
        list,
        first..sides.second,
        &mut write,
        other,
        cut,
        &mut after.winding[0],
    );
    before.second = write;
    after.second = other.len();
    if sides.second < end {
        partition::<AXIS>(
            lines,
            list,
            sides.second..end,
            &mut write,
            other,
            cut,
            &mut after.winding[1],
        );
    }
    list.truncate(write);
    (before, after)
}

/// Partition one side, writing over the entries already read.
#[inline(always)]
fn partition<const AXIS: usize>(
    lines: &mut Vec<Segment>,
    list: &mut [u32],
    range: Range<usize>,
    write: &mut usize,
    other: &mut Vec<u32>,
    (at, start): (i32, i32),
    winding: &mut i32,
) {
    for read in range {
        let index = list[read];
        let line = &mut lines[index as usize];
        if line.before::<AXIS>(at) {
            *winding += line.turns::<AXIS>(start);
            if line.min[AXIS] >= at {
                continue;
            }
        } else if line.after::<AXIS>(at) {
            other.push(index);
            continue;
        } else {
            if line.has(DIAGONAL) {
                *winding += line.turns::<AXIS>(start);
            }
            let next = line.divide::<AXIS>(at);
            other.push(lines.len() as u32);
            lines.push(next);
        }
        list[*write] = index;
        *write += 1;
    }
}
