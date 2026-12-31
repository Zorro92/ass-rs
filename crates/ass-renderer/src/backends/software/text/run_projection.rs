//! The way of a run's glyphs to the screen: they get their size, which is where
//! the border grows, are sheared by `\fax`/`\fay` one by one, each around its
//! own origin, and then turned together by `\frx`, `\fry` and `\frz` in front
//! of a camera. The picture this makes is stretched sideways last, if the
//! frame's pixels are not square.
//!
//! Every glyph starts at a whole 64th of a pixel of the screen, once the run is
//! stretched but before it is turned. All of this is computed in the order that
//! libass does it in, as what lies halfway between two steps is rounded one way
//! or the other by the last digit of a number.
//!
//! Ported from libass's `ass_render.c` (`calc_transform_matrix` and
//! `render_and_combine_glyphs`), which has this notice:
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

use crate::pipeline::outline::GlyphPlace;
use crate::pipeline::RunView;

use super::effects::RunEffects;
use super::matrix::Matrix;

/// The sine and the cosine of an angle.
type Turn = (f64, f64);

/// The projection of a run's glyphs. Its lengths are in 64ths of a pixel, except
/// `column`.
pub(super) struct RunProjection {
    /// The column of the frame that the event is laid out from, in pixels.
    column: f64,
    /// The row that it is laid out from.
    row: f64,
    aspect: f64,
    pen: (f64, f64),
    from_centre: (f64, f64),
    camera: f64,
    /// How far the glyphs are sheared to the right and down.
    shear: (f64, f64),
    /// The turns about the X, Y and Z axes.
    turns: [Turn; 3],
}

/// Pixels as 64ths of a pixel.
fn steps(pixels: f64) -> f64 {
    pixels * 64.0
}

impl RunProjection {
    /// The projection of a run with these effects and this `view`, in a frame
    /// whose pixels are `aspect` times as wide as high.
    pub(super) fn new(view: &RunView, aspect: f64, run: &RunEffects) -> Self {
        let RunView {
            origin,
            pen,
            from_centre,
            camera,
        } = *view;
        Self {
            column: origin.0 * aspect,
            row: steps(origin.1).round_ties_even(),
            aspect,
            pen: (steps(pen.0), steps(pen.1)),
            from_centre: (steps(from_centre.0), steps(from_centre.1)),
            camera: steps(camera),
            shear: (run.shear.across(), run.shear.down()),
            turns: run.rotation.map(|angle| angle.to_radians().sin_cos()),
        }
    }

    /// The width of the frame's pixels over their height.
    pub(super) fn aspect(&self) -> f64 {
        self.aspect
    }

    /// The way from the outline of a glyph at `place` to the screen, in 64ths of
    /// a pixel. The line at the glyph's ascent stays in place when it is
    /// sheared.
    pub(super) fn matrix(&self, place: &GlyphPlace) -> Matrix {
        let pen = (
            self.pen.0 + steps(place.pen.x.into()),
            self.pen.1 + steps(place.pen.y.into()),
        );
        let from_centre = (pen.0 + self.from_centre.0, pen.1 + self.from_centre.1);
        let start = (
            steps(self.column + pen.0 / 64.0 * self.aspect).round_ties_even(),
            self.row + pen.1,
        );
        let (offset_x, offset_y) = place.offset;
        self.placed(from_centre, steps(place.ascent.into()), start)
            .sized(
                (steps(place.scale.0), steps(place.scale.1)),
                (steps(offset_x), steps(offset_y)),
            )
    }

    /// The way of a sheared glyph to the screen that is this far `from_centre`
    /// and starts at `start` before it is turned.
    fn placed(&self, from_centre: (f64, f64), ascent: f64, start: (f64, f64)) -> Matrix {
        let (across, down) = self.shear;
        let [(sin_x, cos_x), (sin_y, cos_y), (sin_z, cos_z)] = self.turns;
        let (sin_x, sin_z) = (-sin_x, -sin_z);

        let x = [1.0, across, from_centre.0 + ascent * across];
        let y = [down, 1.0, from_centre.1];
        let (x, y) = turned(x, y, (sin_z, cos_z));
        let z = y.map(|value| value * sin_x);
        let y = y.map(|value| value * cos_x);
        let (x, mut z) = turned(x, z, (sin_y, cos_y));

        z[2] += self.camera;
        let stretch = self.camera * self.aspect;
        let offset = (
            start.0 - from_centre.0 * self.aspect,
            start.1 - from_centre.1,
        );
        Matrix([
            [0, 1, 2].map(|axis| z[axis] * offset.0 + x[axis] * stretch),
            [0, 1, 2].map(|axis| z[axis] * offset.1 + y[axis] * self.camera),
            z,
        ])
    }
}

/// The rows `a` and `b` of a map once a turn follows it that brings the axis of
/// `a` closer to the one of `b`.
fn turned(a: [f64; 3], b: [f64; 3], (sin, cos): Turn) -> ([f64; 3], [f64; 3]) {
    (
        [0, 1, 2].map(|axis| a[axis] * cos - b[axis] * sin),
        [0, 1, 2].map(|axis| a[axis] * sin + b[axis] * cos),
    )
}

#[cfg(test)]
mod tests;
