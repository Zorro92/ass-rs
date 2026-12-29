//! The way of one glyph from its outline to the screen, in the steps that
//! libass keeps it in: the edges of a glyph land up to an eighth of a pixel
//! next to where they belong, so that glyphs of nearly the same shape and
//! place share a mask.
//!
//! Ported from libass's `ass_render.c` (`quantize_transform`,
//! `restore_transform` and the steps of the border in `get_bitmap_glyph`) and
//! `ass_outline.c` (`ass_outline_transform_3d`). The former has this notice:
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

use tiny_skia::{Path, Point};

use crate::backends::geometry::map_points;
use crate::backends::stroker::PRECISION;
use crate::pipeline::outline::UNITS;

use super::matrix::Matrix;

/// The room in units on every side of an outline that counts with it.
const ROOM: f64 = UNITS;

/// The steps in a pixel for the place and the edges of a glyph.
pub(super) const STEPS: f64 = 8.0;

/// No glyph is drawn with an edge this many steps from its middle.
const MAX_STEPS: f64 = 1_000_000.0;

/// How many times closer to the camera than its middle an edge of a glyph
/// counts at most.
const MAX_CLOSER: f64 = 16.0;

/// The least depth that a point is divided by.
const LEAST_DEPTH: f64 = 0.1;

/// No glyph is drawn with a point this many pixels from its middle.
const MAX_POINT: f64 = 4_194_304.0;

/// The box around an outline's points, in the units of the outline.
#[derive(Clone, Copy)]
pub(super) struct Extent {
    middle: (f64, f64),
    /// Half the width and height, and some room.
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
            half: ((right - left) / 2.0 + ROOM, (bottom - top) / 2.0 + ROOM),
        })
    }

    pub(super) fn middle(&self) -> (f64, f64) {
        self.middle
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
    /// a glyph too large to be drawn, or too small.
    fn in_steps(&self) -> Option<Self> {
        let (across, down) = self.extent.half;
        let half = [across, down];
        let least = self.least_depth(self.extent);
        let steps = |value: f64| {
            let is_near = value.abs() < MAX_STEPS;
            is_near.then(|| value.round_ties_even())
        };
        let mut turn = self.turn;
        let mut widest = 0.0_f64;
        for row in &mut turn {
            for (value, half) in row.iter_mut().zip(half) {
                *value = steps(*value * half * STEPS / least)?;
            }
            widest = widest.max(row[0].abs() + row[1].abs());
        }
        if widest == 0.0 {
            return None;
        }
        let mut tilt = self.tilt;
        let mut depth = 1.0;
        for (value, half) in tilt.iter_mut().zip(half) {
            let closer = steps(*value * half / least * widest)? / widest;
            depth += closer.abs();
            *value = closer / half;
        }
        for row in &mut turn {
            for (value, half) in row.iter_mut().zip(half) {
                *value /= STEPS * half;
            }
        }
        Some(Self {
            turn,
            tilt,
            depth: depth.min(MAX_CLOSER),
            ..*self
        })
    }

    /// The `outline` on the screen with its middle `place` steps from the
    /// corner, its edges in steps and its points at whole 64ths of a pixel.
    pub(super) fn outline(&self, outline: &Path, place: (i32, i32)) -> Option<Path> {
        let map = self.in_steps()?;
        let middle = map.extent.middle;
        let along = |place: i32, way: f64| {
            let point = f64::from(place) / STEPS + (way * 64.0).round_ties_even() / 64.0;
            (way.abs() < MAX_POINT).then_some(point as f32)
        };
        map_points(outline, |point| {
            let x = f64::from(point.x) - middle.0;
            let y = f64::from(point.y) - middle.1;
            let depth = map.tilt[0] * x + map.tilt[1] * y + map.depth;
            let [right, down] = map
                .turn
                .map(|row| (row[0] * x + row[1] * y) / depth.max(LEAST_DEPTH));
            Some(Point::from_xy(
                along(place.0, right)?,
                along(place.1, down)?,
            ))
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
