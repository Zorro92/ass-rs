//! The shape of a glyph on the screen in whole steps, which its mask is made
//! from.
//!
//! Ported from libass's `ass_render.c` (`restore_transform`) and
//! `ass_outline.c` (`ass_outline_transform_2d` and `ass_outline_transform_3d`).
//! The former has this notice:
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

use crate::backends::coverage::PixelArea;
use crate::backends::geometry::map_points;
use crate::backends::stroker::MAX_PLACE;

use super::glyph_map::{Extent, MAX_CLOSER, STEP};
use super::matrix::Matrix;

/// The least depth that a point is divided by.
pub(super) const LEAST_DEPTH: f64 = 0.1;

/// The way of a glyph from its box to the screen, as steps from the middle to
/// the right and the bottom edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct StepMap {
    /// How far across the screen the two edges are, and how far down.
    pub(super) turn: [[i32; 2]; 2],
    /// How much further away they are, where the widest way across the
    /// screen is the distance of the middle.
    pub(super) tilt: [i32; 2],
}

impl StepMap {
    /// Whether the box is large enough for anything of the glyph to be drawn.
    pub(super) fn is_visible(&self) -> bool {
        Self::widest(self.turn) > 0
    }

    /// The steps to the corner of the box that is furthest across or down.
    pub(super) fn widest(turn: [[i32; 2]; 2]) -> i32 {
        let [across, down] = turn.map(|[x, y]| x.abs() + y.abs());
        across.max(down)
    }

    /// The map for the points of an outline of this `extent`, which it was made
    /// for, with the middle `part` steps from the corner of its pixel.
    pub(super) fn projection(&self, extent: Extent, part: (u8, u8)) -> Projection {
        let reach = extent.reach();
        let steps = (STEP / reach.0, STEP / reach.1);
        let scaled = |[x, y]: [i32; 2]| [f64::from(x) * steps.0, f64::from(y) * steps.1];
        let widest = 1.0 / STEP / f64::from(Self::widest(self.turn).max(1));
        let tilt = scaled(self.tilt).map(|closer| closer * widest);
        let depth = 1.0 + tilt[0].abs() * reach.0 + tilt[1].abs() * reach.1;
        let depth = [tilt[0], tilt[1], depth.min(MAX_CLOSER)];
        let moved = |turn: [i32; 2], part: u8| {
            let start = f64::from(part) * STEP;
            let [x, y] = scaled(turn);
            [x + depth[0] * start, y + depth[1] * start, depth[2] * start]
        };
        let (x, y) = extent.middle;
        let rows = [
            moved(self.turn[0], part.0),
            moved(self.turn[1], part.1),
            depth,
        ];
        Projection {
            extent,
            matrix: Matrix(
                rows.map(|[across, down, start]| [across, down, start - (across * x + down * y)]),
            ),
            is_tilted: self.tilt != [0, 0],
        }
    }
}

/// The way of the points of an outline to the screen.
pub(super) struct Projection {
    extent: Extent,
    /// The way in 64ths of a pixel from the corner of the pixel that the middle
    /// is in.
    matrix: Matrix,
    is_tilted: bool,
}

impl Projection {
    /// Where a point of the outline is on the screen in whole 64ths of a pixel,
    /// or `None` when that is too far away.
    fn place(&self, point: (f64, f64)) -> Option<(f64, f64)> {
        let [mut x, mut y, depth] = self.matrix.apply(point);
        if self.is_tilted {
            let nearness = 1.0 / depth.max(LEAST_DEPTH);
            x *= nearness;
            y *= nearness;
        }
        let is_near = |place: f64| place.abs() < f64::from(MAX_PLACE);
        (is_near(x) && is_near(y)).then(|| (x.round_ties_even(), y.round_ties_even()))
    }

    /// The `outline` on the screen in pixels.
    pub(super) fn outline(&self, outline: &Path) -> Option<Path> {
        map_points(outline, |point| {
            let (x, y) = self.place((point.x.into(), point.y.into()))?;
            Some(Point::from_xy((x / 64.0) as f32, (y / 64.0) as f32))
        })
    }

    /// The pixels that the box takes with its room, or none when a part of it is
    /// too far away.
    pub(super) fn area(&self) -> PixelArea {
        let (x, y) = self.extent.middle;
        let (across, down) = self.extent.reach();
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let places =
            corners.map(|(right, below)| self.place((x + right * across, y + below * down)));
        places
            .into_iter()
            .flatten()
            .fold((0, 0, 0, 0), |area, (x, y)| {
                let (x, y) = (x / 64.0, y / 64.0);
                (
                    area.0.min(x.floor() as i32),
                    area.1.min(y.floor() as i32),
                    area.2.max(x.ceil() as i32),
                    area.3.max(y.ceil() as i32),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use tiny_skia::{PathBuilder, Rect};

    use super::{Extent, StepMap};

    /// The box of an outline, 640 units with its room and 320 without.
    fn extent() -> Extent {
        let rect = Rect::from_xywh(0.0, 0.0, 512.0, 192.0).expect("rect");
        Extent::of([&PathBuilder::from_rect(rect)]).expect("extent")
    }

    #[test]
    fn the_area_holds_the_box_with_its_room() {
        let area = |turn, tilt| StepMap { turn, tilt }.projection(extent(), (0, 0)).area();
        assert_eq!(area([[41, 0], [0, 16]], [0, 0]), (-6, -2, 6, 2));
        assert_eq!(area([[0, 16], [-41, 0]], [0, 0]), (-2, -6, 2, 6));
        let (left, _, right, _) = area([[40, 0], [0, 16]], [20, 0]);
        assert_eq!((left, right), (-5, 3), "the left side is closer");
    }
}
