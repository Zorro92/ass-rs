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

    pub fn translate(&mut self, origin: [i32; 2]) {
        for (axis, offset) in origin.into_iter().enumerate() {
            self.min[axis] -= offset;
            self.max[axis] -= offset;
            self.c -= i64::from(self.ab[axis]) * i64::from(offset);
        }
    }

    /// When a previous cut made the bound inexact, evaluate the line
    /// equation at the corresponding end of the other axis instead.
    fn past<const AXIS: usize>(&self, at: i32, far: bool, flag: u8, c: i64) -> bool {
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
        let distance = c - i64::from(self.ab[cross]) * i64::from(bound);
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

    /// Split along X (axis 0) or Y (axis 1). Return the winding change
    /// at the second rectangle's origin. Compact the first half in place.
    pub fn split<const AXIS: usize>(
        lines: &mut Vec<Self>,
        start: usize,
        other: &mut Vec<Self>,
        at: i32,
    ) -> i32 {
        let [near, far, cross_near, cross_far] = if AXIS == 0 {
            [LEFT, RIGHT, TOP, BOTTOM]
        } else {
            [TOP, BOTTOM, LEFT, RIGHT]
        };
        let cross = 1 - AXIS;
        let mut winding = 0;
        let mut write = start;
        other.reserve(lines.len() - start);
        for read in start..lines.len() {
            let mut line = lines[read];
            let diagonal = line.has(DIAGONAL);
            let a = line.ab[AXIS];
            let delta = if line.min[cross] == 0 && line.has(cross_near) {
                if a < 0 {
                    1
                } else {
                    -1
                }
            } else {
                0
            };
            let c = line.c - i64::from(a) * i64::from(at);
            if line.past::<AXIS>(at, true, far, c) {
                winding += delta;
                if line.min[AXIS] >= at {
                    continue;
                }
                line.max[AXIS] = line.max[AXIS].min(at);
            } else {
                let mut next = line;
                next.c = c;
                next.max[AXIS] -= at;
                if line.past::<AXIS>(at, false, near, c) {
                    next.min[AXIS] = (line.min[AXIS] - at).max(0);
                    if next.min[AXIS] == 0 && line.has(near | DIAGONAL) {
                        next.flags &= !cross_near;
                    }
                    other.push(next);
                    continue;
                }
                if diagonal {
                    winding += delta;
                }
                next.min[AXIS] = 0;
                line.max[AXIS] = at;
                line.flags &= !cross_near;
                next.flags &= !cross_far;
                if diagonal {
                    core::mem::swap(&mut line.flags, &mut next.flags);
                }
                line.flags |= far;
                next.flags |= near;
                other.push(next);
            }
            lines[write] = line;
            write += 1;
        }
        lines.truncate(write);
        winding
    }
}

/// The quadratic approximation to the reciprocal used by libass.
fn scale(span: u32) -> i32 {
    let x = u64::from(span);
    let square = (x * x) >> 32;
    (((0x5333_3333 * square) >> 32) + 0x8810_624d - ((0xbbc6_a7ef * x) >> 32)) as i32
}
