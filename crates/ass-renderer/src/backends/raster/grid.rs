//! The bitmap bounds from libass's `ass_bitmap.c`, computed after flattening.
//!
//! Copyright (C) 2006 Evgeniy Stepanov <eugeni.stepanov@gmail.com>
//! Copyright (C) 2011 Grigori Goronzy <greg@chown.ath.cx>
//! Copyright (c) 2011-2014, Yu Zhuohuang <yuzhuohuang@qq.com>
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

use super::segment::Segment;
use super::tree::Region;
use crate::backends::coverage::PixelArea;

/// The most bytes of a mask, with the room to place its first row.
const MAX_BYTES: i64 = i32::MAX as i64 - ROW_STEP;

/// The rows of masks are a multiple of this many bytes long, as in libass with
/// AVX2.
const ROW_STEP: i64 = 32;

/// Whether libass makes a mask of this width and height in pixels
/// (`ass_alloc_bitmap`). Nothing is drawn of larger ones.
pub(crate) fn has_mask((width, height): (i64, i64)) -> bool {
    let row = (width + ROW_STEP - 1) & -ROW_STEP;
    row <= MAX_BYTES / height.max(1)
}

/// The pixels around some lines, and the tiles that they are drawn in.
#[derive(Clone, Copy)]
pub(crate) struct Grid {
    origin: [i32; 2],
    end: [i32; 2],
}

impl Grid {
    pub(super) fn new<'a>(lines: impl Iterator<Item = &'a Segment>) -> Option<Self> {
        let mut min = [i32::MAX; 2];
        let mut max = [i32::MIN; 2];
        for line in lines {
            for axis in 0..2 {
                min[axis] = min[axis].min(line.min[axis]);
                max[axis] = max[axis].max(line.max[axis]);
            }
        }
        if min[0] > max[0] {
            return None;
        }
        Some(Self {
            origin: min.map(|v| (v - 1) >> 6),
            end: max.map(|v| (v + 127) >> 6),
        })
    }

    /// The pixels around the lines, with one to the right and below in which a
    /// shadow can move.
    pub(crate) fn area(self) -> PixelArea {
        (self.origin[0], self.origin[1], self.end[0], self.end[1])
    }

    /// The pixels of the whole tiles that the lines are drawn in.
    pub(crate) fn tiles(self) -> PixelArea {
        let [width, height] = self.size();
        let (left, top) = (self.origin[0], self.origin[1]);
        (left, top, left + width, top + height)
    }

    fn size(self) -> [i32; 2] {
        core::array::from_fn(|i| (self.end[i] - self.origin[i] + 15) & !15)
    }

    pub(super) fn prepare(self, lines: &mut [Segment], offset: [i32; 2]) -> Region {
        let units = self.origin.map(|v| v << 6);
        for line in lines {
            line.translate(units);
        }
        let origin = core::array::from_fn(|i| self.origin[i].saturating_sub(offset[i]));
        Region {
            origin,
            corner: [0; 2],
            size: self.size(),
        }
    }
}
