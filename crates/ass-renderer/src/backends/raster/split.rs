//! Split both sides of a region with the cuts from libass.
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

use super::segment::{Segment, Sides, DIAGONAL};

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
