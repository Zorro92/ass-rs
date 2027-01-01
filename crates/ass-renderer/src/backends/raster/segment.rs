//! Normalized lines and their bounds, from libass's `ass_rasterizer.c`.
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

use super::curves::Point;

pub(super) const DOWN: u8 = 1;
pub(super) const DIAGONAL: u8 = 2;
pub(super) const LEFT: u8 = 4;
const RIGHT: u8 = 8;
const TOP: u8 = 16;
const BOTTOM: u8 = 32;

/// The line `a*x + b*y = c` in 64ths of a pixel. After splitting, some
/// bounds are conservative. Only sides marked in `flags` are exact.
#[derive(Clone, Copy)]
pub(super) struct Segment {
    pub min: [i32; 2],
    pub max: [i32; 2],
    pub ab: [i32; 2],
    pub c: i64,
    pub scale: i32,
    pub flags: u8,
}

impl Segment {
    pub fn new((x, y): Point, (u, v): Point) -> Option<Self> {
        let (dx, dy) = ((u - x) as i32, (v - y) as i32);
        let span = dx.unsigned_abs().max(dy.unsigned_abs());
        let shift = 30 - span.checked_ilog2()?;
        let ab = [dy << shift, -dx << shift];
        let c = i64::from(ab[0]) * x + i64::from(ab[1]) * y;
        let mut flags = LEFT | RIGHT | TOP | BOTTOM;
        if dx < 0 {
            flags ^= DIAGONAL;
        }
        if dy >= 0 {
            flags ^= DOWN | DIAGONAL;
        }
        Some(Self {
            min: [x.min(u) as i32, y.min(v) as i32],
            max: [x.max(u) as i32, y.max(v) as i32],
            ab,
            c,
            flags,
            scale: scale(span << (shift + 1)),
        })
    }

    pub fn has(self, bits: u8) -> bool {
        self.flags & bits == bits
    }

    /// Go on with coordinates that are relative to this `origin`.
    pub fn translate(&mut self, origin: [i32; 2]) {
        for (axis, offset) in origin.into_iter().enumerate() {
            self.min[axis] -= offset;
            self.max[axis] -= offset;
            self.c -= i64::from(self.ab[axis]) * i64::from(offset);
        }
    }

    /// When a previous cut made the bound inexact, evaluate the line
    /// equation at the corresponding end of the other axis instead.
    fn past<const AXIS: usize>(&self, at: i32, far: bool, flag: u8) -> bool {
        if self.has(flag) {
            return if far {
                self.max[AXIS] <= at
            } else {
                self.min[AXIS] >= at
            };
        }
        let cross = 1 - AXIS;
        let bound = if self.has(DIAGONAL) == far {
            self.max[cross]
        } else {
            self.min[cross]
        };
        let along = i64::from(self.ab[AXIS]) * i64::from(at);
        let distance = self.c - along - i64::from(self.ab[cross]) * i64::from(bound);
        let reverse = if far {
            self.ab[AXIS] > 0
        } else {
            self.ab[AXIS] < 0
        };
        if reverse {
            distance <= 0
        } else {
            distance >= 0
        }
    }

    /// Cut the line to its part before `at`, in an area that starts at `start` on
    /// the other axis.
    #[inline(always)]
    fn cut<const AXIS: usize>(&mut self, at: i32, start: i32) -> Cut {
        let [near, far, cross_near, cross_far] = if AXIS == 0 {
            [LEFT, RIGHT, TOP, BOTTOM]
        } else {
            [TOP, BOTTOM, LEFT, RIGHT]
        };
        let turns = match self.min[1 - AXIS] == start && self.has(cross_near) {
            true if self.ab[AXIS] < 0 => 1,
            true => -1,
            false => 0,
        };
        if self.past::<AXIS>(at, true, far) {
            if self.min[AXIS] >= at {
                return Cut::Gone(turns);
            }
            self.max[AXIS] = self.max[AXIS].min(at);
            return Cut::Before(turns);
        }
        if self.past::<AXIS>(at, false, near) {
            self.min[AXIS] = self.min[AXIS].max(at);
            if self.min[AXIS] == at && self.has(near | DIAGONAL) {
                self.flags &= !cross_near;
            }
            return Cut::After;
        }
        let mut next = *self;
        let is_diagonal = self.has(DIAGONAL);
        next.min[AXIS] = at;
        self.max[AXIS] = at;
        self.flags &= !cross_near;
        next.flags &= !cross_far;
        if is_diagonal {
            core::mem::swap(&mut self.flags, &mut next.flags);
        }
        self.flags |= far;
        next.flags |= near;
        Cut::Both(next, if is_diagonal { turns } else { 0 })
    }
}

/// Where a line is once its area is cut in two, and the winding change that it
/// makes at the origin of the second part.
enum Cut {
    /// It touches the cut from before it, and there is nothing of it in either
    /// part.
    Gone(i32),
    Before(i32),
    After,
    /// It was cut as well, and this is its second part.
    Both(Segment, i32),
}

/// Split the `lines` that `list` has from `first` on along X (axis 0) or Y (axis
/// 1), of both sides. Those of the first half take the place of the split ones,
/// and those of the second one go to `other`. The cut is `at` this place, in an
/// area that starts at `start` on the other axis.
pub(super) fn split<const AXIS: usize>(
    lines: &mut Vec<Segment>,
    (list, first): (&mut Vec<u32>, usize),
    sides: Sides,
    other: &mut Vec<u32>,
    (at, start): (i32, i32),
) -> (Sides, Sides) {
    other.reserve(list.len() - first);
    let (mut before, mut after) = (sides, sides);
    let mut write = first;
    for (side, range) in [first..sides.second, sides.second..list.len()]
        .into_iter()
        .enumerate()
    {
        if side == 1 {
            (before.second, after.second) = (write, other.len());
        }
        let mut winding = after.winding[side];
        for read in range {
            let line = list[read];
            match lines[line as usize].cut::<AXIS>(at, start) {
                Cut::Gone(turns) => winding += turns,
                Cut::Before(turns) => {
                    winding += turns;
                    list[write] = line;
                    write += 1;
                }
                Cut::After => other.push(line),
                Cut::Both(next, turns) => {
                    winding += turns;
                    list[write] = line;
                    write += 1;
                    other.push(lines.len() as u32);
                    lines.push(next);
                }
            }
        }
        after.winding[side] = winding;
    }
    list.truncate(write);
    (before, after)
}

/// The two sides of a shape in one list of lines, each with its own winding. A
/// shape without a second one has no lines for it.
#[derive(Clone, Copy)]
pub(super) struct Sides {
    /// Where the lines of the second side start.
    pub second: usize,
    /// The winding of each side at the origin.
    pub winding: [i32; 2],
}

/// The quadratic approximation to the reciprocal used by libass.
fn scale(span: u32) -> i32 {
    let x = u64::from(span);
    let square = (x * x) >> 32;
    (((0x5333_3333 * square) >> 32) + 0x8810_624d - ((0xbbc6_a7ef * x) >> 32)) as i32
}
