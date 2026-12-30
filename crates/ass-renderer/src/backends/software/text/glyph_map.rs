//! The way of one glyph from its outline to the screen, in the steps that
//! libass keeps it in: the edges of a glyph land up to an eighth of a pixel
//! next to where they belong, so that glyphs of nearly the same shape and
//! place share a mask.
//!
//! Ported from libass's `ass_render.c` (`quantize_transform` and the steps of
//! the border in `get_bitmap_glyph`), which has this notice:
//!
//! Copyright (C) 2006 Evgeniy Stepanov <eugeni.stepanov@gmail.com>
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

use tiny_skia::Path;

use crate::backends::stroker::PRECISION;
use crate::pipeline::outline::UNITS;

use super::matrix::Matrix;
use super::step_map::StepMap;

/// The room in units on every side of an outline that counts with it.
const ROOM: f64 = UNITS;

/// The steps in a pixel for the place and the edges of a glyph.
pub(super) const STEPS: f64 = 8.0;

/// No glyph is drawn with an edge this many steps from its middle, or with its
/// middle this many from the corner of the screen.
pub(super) const MAX_STEPS: f64 = 1_000_000.0;

/// How many times closer to the camera than its middle an edge of a glyph
/// counts at most.
pub(super) const MAX_CLOSER: f64 = 16.0;

/// The box around an outline's points, in the units of the outline.
#[derive(Clone, Copy)]
pub(super) struct Extent {
    pub(super) middle: (f64, f64),
    /// Half the width and height, and some room.
    pub(super) half: (f64, f64),
}

impl Default for Extent {
    /// The room around a glyph without an outline.
    fn default() -> Self {
        Self {
            middle: (0.0, 0.0),
            half: (ROOM, ROOM),
        }
    }
}

impl Extent {
    /// The box around `outlines`, or `None` without an outline.
    pub(super) fn of<'a>(outlines: impl IntoIterator<Item = &'a Path>) -> Option<Self> {
        let sides = |outline: &Path| {
            let bounds = outline.bounds();
            [bounds.left(), bounds.top(), bounds.right(), bounds.bottom()].map(f64::from)
        };
        let [left, top, right, bottom] = outlines.into_iter().map(sides).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })?;
        Some(Self {
            middle: ((left + right) / 2.0, (top + bottom) / 2.0),
            half: ((right - left) / 2.0 + ROOM, (bottom - top) / 2.0 + ROOM),
        })
    }

    /// The box with a `border` around it.
    fn grown(&self, border: (f64, f64)) -> Self {
        Self {
            half: (self.half.0 + border.0, self.half.1 + border.1),
            ..*self
        }
    }
}

/// The map of one glyph, from the middle of its box to where that is on the
/// screen.
pub(super) struct GlyphMap {
    extent: Extent,
    /// Where the middle is on the screen.
    centre: (f64, f64),
    /// What a way from the middle becomes before the division by its depth.
    turn: [[f64; 2]; 2],
    /// What such a way adds to the depth.
    tilt: [f64; 2],
    /// The depth of the middle.
    depth: f64,
}

impl GlyphMap {
    /// The part of `matrix` for an outline of this `extent`, or `None` for a
    /// glyph with its middle behind the camera.
    pub(super) fn new(matrix: &Matrix, extent: Extent) -> Option<Self> {
        let [x, y, depth] = matrix.apply(extent.middle);
        if depth.is_nan() || depth <= 0.0 {
            return None;
        }
        let centre = (x / depth, y / depth);
        let [across, down, tilt] = matrix.0;
        let from_centre =
            |row: [f64; 3], centre: f64| [row[0] - tilt[0] * centre, row[1] - tilt[1] * centre];
        Some(Self {
            extent,
            centre,
            turn: [from_centre(across, centre.0), from_centre(down, centre.1)],
            tilt: [tilt[0], tilt[1]],
            depth,
        })
    }

    pub(super) fn extent(&self) -> Extent {
        self.extent
    }

    pub(super) fn centre(&self) -> (f64, f64) {
        self.centre
    }

    /// The depth of the point of `extent` that is closest to the camera.
    fn least_depth(&self, extent: Extent) -> f64 {
        let (across, down) = extent.half;
        let closer = self.tilt[0].abs() * across + self.tilt[1].abs() * down;
        (self.depth - closer).max(self.depth / MAX_CLOSER)
    }

    /// The map with the edges of the glyph moved to whole steps, or `None` for
    /// a glyph too large to be drawn.
    pub(super) fn steps(&self) -> Option<StepMap> {
        let (across, down) = self.extent.half;
        let least = self.least_depth(self.extent);
        let steps = |value: f64| {
            let is_near = value.abs() < MAX_STEPS;
            is_near.then(|| value.round_ties_even() as i32)
        };
        let edges = |[x, y]: [f64; 2]| {
            let [x, y] = [x * across, y * down].map(|way| steps(way * STEPS / least));
            Some([x?, y?])
        };
        let turn = [edges(self.turn[0])?, edges(self.turn[1])?];
        let widest = StepMap::widest(turn);
        let closer = [self.tilt[0] * across, self.tilt[1] * down];
        let [x, y] = closer.map(|depth| steps(depth / least * f64::from(widest)));
        Some(StepMap {
            turn,
            tilt: [x?, y?],
        })
    }

    /// The powers of two that the outline is made larger by for its border,
    /// which grows by whole steps of the stroker: the larger the glyph is drawn,
    /// the finer they are. The `border` is the width of it across and down in
    /// units.
    pub(super) fn border_powers(&self, border: (f64, f64)) -> (i32, i32) {
        let extent = self.extent.grown(border);
        let least = self.least_depth(extent);
        let [[xx, xy], [yx, yy]] = self.turn.map(|row| row.map(f64::abs));
        let (across, down) = extent.half;
        let reach = (xx * across + xy * down).max(yx * across + yy * down) / least;
        let power = |along: f64, tilt: f64| {
            let step = (along + tilt.abs() * reach) / least;
            power_above(step * f64::from(PRECISION) * STEPS)
        };
        (
            power(xx.max(yx), self.tilt[0]),
            power(xy.max(yy), self.tilt[1]),
        )
    }
}

/// The exponent of the least power of two above `value`, and 0 for 0.
fn power_above(value: f64) -> i32 {
    if value < f64::MIN_POSITIVE {
        return 0;
    }
    ((value.to_bits() >> 52) & 0x7FF) as i32 - 1022
}

#[cfg(test)]
mod tests;
