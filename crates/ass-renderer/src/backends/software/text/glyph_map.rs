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

use crate::backends::stroker::{MAX_PLACE, PRECISION};
use crate::pipeline::outline::UNITS;

use super::glyph_mask::BorderSteps;
use super::matrix::Matrix;
use super::step_map::StepMap;

/// The room in units on every side of an outline that counts with it.
const ROOM: f64 = UNITS;

/// The 64ths of a pixel in a step, which the place and the edges of a glyph
/// are moved by.
pub(super) const STEP: f64 = 8.0;

/// No glyph is drawn with an edge this many steps from its middle, or with its
/// middle this many from the corner of the screen.
const MAX_STEPS: f64 = 1_000_000.0;

/// How many times closer to the camera than its middle an edge of a glyph
/// counts at most.
pub(super) const MAX_CLOSER: f64 = 16.0;

/// The box around an outline's points, in the units of the outline. The one of
/// a glyph without an outline has no size and lies at its origin.
#[derive(Clone, Copy, Default)]
pub(super) struct Extent {
    pub(super) middle: (f64, f64),
    /// Half the width and height.
    half: (f64, f64),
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
            half: ((right - left) / 2.0, (bottom - top) / 2.0),
        })
    }

    /// Half the width and height of the box with its room.
    pub(super) fn reach(&self) -> (f64, f64) {
        self.reach_with((0.0, 0.0))
    }

    /// The same with a `border` around the outline.
    fn reach_with(&self, border: (f64, f64)) -> (f64, f64) {
        (
            self.half.0 + (border.0 + ROOM),
            self.half.1 + (border.1 + ROOM),
        )
    }
}

/// The map of one glyph, from the middle of its box to where that is on the
/// screen, in 64ths of a pixel.
pub(super) struct GlyphMap {
    extent: Extent,
    /// Where the middle is on the screen, in steps.
    middle: (f64, f64),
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
        let Matrix(rows) = matrix;
        let (x, y) = extent.middle;
        let [across, down, depth] = rows.map(|row| row[2] + (row[0] * x + row[1] * y));
        if depth <= 0.0 {
            return None;
        }
        let nearness = 1.0 / depth;
        let middle = (across * nearness, down * nearness);
        let tilt = [rows[2][0], rows[2][1]];
        let from_middle =
            |row: [f64; 3], middle: f64| [row[0] - tilt[0] * middle, row[1] - tilt[1] * middle];
        Some(Self {
            extent,
            middle: (middle.0 / STEP, middle.1 / STEP),
            turn: [
                from_middle(rows[0], middle.0),
                from_middle(rows[1], middle.1),
            ],
            tilt,
            depth,
        })
    }

    pub(super) fn extent(&self) -> Extent {
        self.extent
    }

    /// The whole steps to the middle once it is moved back by `rest`, or `None`
    /// when it is too far away to be drawn.
    pub(super) fn place(&self, rest: (f64, f64)) -> Option<(i32, i32)> {
        Some((
            whole_steps(self.middle.0 - rest.0)?,
            whole_steps(self.middle.1 - rest.1)?,
        ))
    }

    /// How far the middle is from the `place` it was moved to.
    pub(super) fn rest(&self, place: (i32, i32)) -> (f64, f64) {
        (
            self.middle.0 - f64::from(place.0),
            self.middle.1 - f64::from(place.1),
        )
    }

    /// The depth of the point of a box that reaches this far that is closest to
    /// the camera.
    fn least_depth(&self, (across, down): (f64, f64)) -> f64 {
        let least = self.depth - self.tilt[0].abs() * across - self.tilt[1].abs() * down;
        least.max(self.depth / MAX_CLOSER)
    }

    /// The map with the edges of the glyph moved to whole steps, or `None` for
    /// a glyph too large to be drawn.
    pub(super) fn steps(&self) -> Option<StepMap> {
        let reach = self.extent.reach();
        let steps = 1.0 / STEP / self.least_depth(reach);
        let (across, down) = (reach.0 * steps, reach.1 * steps);
        let edges = |[x, y]: [f64; 2]| Some([whole_steps(x * across)?, whole_steps(y * down)?]);
        let turn = [edges(self.turn[0])?, edges(self.turn[1])?];
        let widest = STEP * f64::from(StepMap::widest(turn));
        let tilt = [
            whole_steps(self.tilt[0] * (across * widest))?,
            whole_steps(self.tilt[1] * (down * widest))?,
        ];
        Some(StepMap { turn, tilt })
    }

    /// How the outline is made larger for a border of this `width` across and
    /// down in units, and the steps of the stroker that it grows by: the larger
    /// the glyph is drawn, the finer they are. `None` for one too wide to be
    /// drawn.
    pub(super) fn border_steps(&self, width: (f64, f64)) -> Option<BorderSteps> {
        let (across, down) = self.extent.reach_with(width);
        let nearness = 1.0 / self.least_depth((across, down));
        let [[xx, xy], [yx, yy]] = self.turn.map(|row| row.map(f64::abs));
        let [zx, zy] = self.tilt.map(f64::abs);
        let widest = (xx * across + xy * down).max(yx * across + yy * down) * nearness;
        let finer = nearness * (f64::from(PRECISION) / STEP);
        let powers = (
            power_above(finer * (xx.max(yx) + zx * widest)),
            power_above(finer * (xy.max(yy) + zy * widest)),
        );
        let steps = |width: f64, power: i32| {
            let width = width * 2.0_f64.powi(power);
            let is_drawn = width < f64::from(MAX_PLACE);
            is_drawn.then(|| (width / f64::from(PRECISION)).round_ties_even() as i32)
        };
        Some((
            powers,
            (steps(width.0, powers.0)?, steps(width.1, powers.1)?),
        ))
    }
}

/// The nearest whole number of steps, or `None` when they are too many to be
/// drawn.
fn whole_steps(steps: f64) -> Option<i32> {
    (steps.abs() < MAX_STEPS).then(|| steps.round_ties_even() as i32)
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
