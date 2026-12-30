//! The shape of a glyph on the screen in whole steps, which its mask is made
//! from.
//!
//! Ported from libass's `ass_render.c` (`restore_transform`) and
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

use crate::backends::coverage::PixelArea;
use crate::backends::geometry::map_points;

use super::glyph_map::{Extent, MAX_CLOSER, STEPS};

/// The least depth that a point is divided by.
const LEAST_DEPTH: f64 = 0.1;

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
    /// The steps to the corner of the box that is furthest across or down. They
    /// are 0 for a glyph so small that nothing of it is drawn.
    pub(super) fn widest(turn: [[i32; 2]; 2]) -> i32 {
        let [across, down] = turn.map(|[x, y]| x.abs() + y.abs());
        across.max(down)
    }

    /// The map for the points of an outline of this `extent`, which it was
    /// made for.
    pub(super) fn projection(&self, extent: Extent) -> Projection {
        let widest = f64::from(Self::widest(self.turn).max(1));
        let half = [extent.half.0, extent.half.1];
        let mut tilt = self.tilt.map(|steps| f64::from(steps) / widest);
        let depth = 1.0 + tilt[0].abs() + tilt[1].abs();
        let mut turn = self.turn.map(|row| row.map(f64::from));
        for ((tilt, half), axis) in tilt.iter_mut().zip(half).zip(0..) {
            *tilt /= half;
            for row in &mut turn {
                row[axis] /= STEPS * half;
            }
        }
        Projection {
            extent,
            turn,
            tilt,
            depth: depth.min(MAX_CLOSER),
        }
    }
}

/// The way of the points of an outline to the screen.
pub(super) struct Projection {
    extent: Extent,
    /// What a way from the middle becomes before the division by its depth.
    turn: [[f64; 2]; 2],
    /// What such a way adds to the depth.
    tilt: [f64; 2],
    /// The depth of the middle.
    depth: f64,
}

impl Projection {
    /// The way on the screen from the middle to where a point is that is
    /// `(x, y)` from it in the outline, in whole 64ths of a pixel.
    fn way(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let depth = self.tilt[0] * x + self.tilt[1] * y + self.depth;
        let along = |row: [f64; 2]| {
            let way = (row[0] * x + row[1] * y) / depth.max(LEAST_DEPTH);
            (way * 64.0).round_ties_even() / 64.0
        };
        (along(self.turn[0]), along(self.turn[1]))
    }

    /// The `outline` on the screen with its middle `part` steps from the
    /// corner.
    pub(super) fn outline(&self, outline: &Path, part: (u8, u8)) -> Option<Path> {
        let (left, top) = (f64::from(part.0) / STEPS, f64::from(part.1) / STEPS);
        let middle = self.extent.middle;
        map_points(outline, |point| {
            let from_middle = (f64::from(point.x) - middle.0, f64::from(point.y) - middle.1);
            let (right, down) = self.way(from_middle);
            Some(Point::from_xy((left + right) as f32, (top + down) as f32))
        })
    }

    /// The pixels around the middle that the box takes with its room.
    pub(super) fn area(&self) -> PixelArea {
        let (across, down) = self.extent.half;
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let ways = corners.map(|(x, y)| self.way((x * across, y * down)));
        ways.into_iter().fold((0, 0, 0, 0), |area, (x, y)| {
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
        let area = |turn, tilt| StepMap { turn, tilt }.projection(extent()).area();
        assert_eq!(area([[41, 0], [0, 16]], [0, 0]), (-6, -2, 6, 2));
        assert_eq!(area([[0, 16], [-41, 0]], [0, 0]), (-2, -6, 2, 6));
        let (left, _, right, _) = area([[40, 0], [0, 16]], [20, 0]);
        assert_eq!((left, right), (-5, 3), "the left side is closer");
    }
}
