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

    /// Signed scale for the only line in a region, or none if both
    /// sides of it have nonzero winding.
    #[inline(always)]
    pub fn plane_scale(&self, winding: i32) -> Option<i32> {
        let add = self.has(DIAGONAL | LEFT) == self.has(DOWN);
        match winding + i32::from(add) {
            0 => Some(-self.scale),
            1 => Some(self.scale),
            _ => None,
        }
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
    #[inline(always)]
    fn past<const AXIS: usize>(&self, at: i32, far: bool, flag: u8) -> bool {
        if (far && self.max[AXIS] <= at) || (!far && self.min[AXIS] >= at) {
            return true;
        }
        if self.has(flag) {
            return false;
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

    /// The winding change along the edge that starts at the near corner.
    #[inline(always)]
    pub fn turns<const AXIS: usize>(&self, start: i32) -> i32 {
        let edge = if AXIS == 0 { TOP } else { LEFT };
        match self.min[1 - AXIS] == start && self.has(edge) {
            true if self.ab[AXIS] < 0 => 1,
            true => -1,
            false => 0,
        }
    }

    /// Keep the part before the cut, if the whole line is on that side.
    #[inline(always)]
    pub fn before<const AXIS: usize>(&mut self, at: i32) -> bool {
        let far = if AXIS == 0 { RIGHT } else { BOTTOM };
        if !self.past::<AXIS>(at, true, far) {
            return false;
        }
        self.max[AXIS] = self.max[AXIS].min(at);
        true
    }

    /// Keep a line beyond the cut. A diagonal starting exactly on it no
    /// longer contributes to the winding along the adjacent edge.
    #[inline(always)]
    pub fn after<const AXIS: usize>(&mut self, at: i32) -> bool {
        let (near, cross) = if AXIS == 0 { (LEFT, TOP) } else { (TOP, LEFT) };
        if !self.past::<AXIS>(at, false, near) {
            return false;
        }
        self.min[AXIS] = self.min[AXIS].max(at);
        if self.min[AXIS] == at && self.has(near | DIAGONAL) {
            self.flags &= !cross;
        }
        true
    }

    /// Split a crossing line in place and return the part beyond the cut.
    #[inline(always)]
    pub fn divide<const AXIS: usize>(&mut self, at: i32) -> Self {
        let [near, far, cross_near, cross_far] = if AXIS == 0 {
            [LEFT, RIGHT, TOP, BOTTOM]
        } else {
            [TOP, BOTTOM, LEFT, RIGHT]
        };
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
        next
    }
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
