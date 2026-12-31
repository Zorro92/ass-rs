//! The part of a run's masks that can reach the frame.
//!
//! A mask is rasterized whole when it can be, so it serves the run wherever
//! it moves. Of a run many times larger than the frame, such as a letter that
//! is zoomed into, only this part is, which bounds the memory and the time it
//! takes. libass rasterizes all of it, or nothing when memory runs out.

use crate::backends::blur::blur_reach;
use crate::backends::coverage::{size, PixelArea};

use super::composed::around;
use super::effects::RunEffects;
use super::glyph_mask::GlyphShape;

/// How many times the frame's pixels a mask may have to be kept whole.
const MAX_FRAMES: i64 = 4;

/// What large masks are cut to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Cut {
    /// The pixels that show in the frame, themselves, blurred or as shadow.
    pub(super) area: PixelArea,
    /// How many pixels the start of the masks can be moved by across and down
    /// for the same blur, if they are blurred.
    pub(super) steps: Option<(i32, i32)>,
}

/// A frame around the pixel that a run's masks are placed from.
pub(super) struct Window<'a> {
    run: &'a RunEffects,
    pixel: (i32, i32),
    /// The width and height of the frame.
    frame: (i32, i32),
}

impl<'a> Window<'a> {
    /// The window of a `frame`-sized picture for a run placed from `pixel`.
    pub(super) fn new(run: &'a RunEffects, pixel: (i32, i32), frame: (u32, u32)) -> Self {
        let frame = (
            i32::try_from(frame.0).unwrap_or(i32::MAX),
            i32::try_from(frame.1).unwrap_or(i32::MAX),
        );
        Self { run, pixel, frame }
    }

    /// What masks that are too large to be kept whole are cut to.
    fn part_in_frame(&self) -> Cut {
        let reach = blur_reach(self.run.blur);
        let blur = reach.map(|(x, y)| (x.spread, y.spread));
        let blur = blur.unwrap_or_default();
        let edge = self.run.edge_blur as i32 + 1;
        let shadow = self.run.shadow_place();
        let along = |pixel: i32, size: i32, shadow: i32, blur: i32| {
            let spread = blur.saturating_add(edge);
            let shadow = (shadow.saturating_add(63) >> 6).clamp(-size, size);
            let start = 0_i32.saturating_sub(pixel).saturating_sub(spread);
            let end = size.saturating_sub(pixel).saturating_add(spread);
            (
                start.saturating_sub(shadow.max(0)),
                end.saturating_sub(shadow.min(0)),
            )
        };
        let (left, right) = along(self.pixel.0, self.frame.0, shadow.0, blur.0);
        let (top, bottom) = along(self.pixel.1, self.frame.1, shadow.1, blur.1);
        Cut {
            area: (left, top, right, bottom),
            steps: reach.map(|(x, y)| (x.period, y.period)),
        }
    }

    /// Whether masks with this `cut` have all that shows in this window.
    pub(super) fn shows(&self, cut: Option<Cut>) -> bool {
        cut.is_none_or(|cut| cut == self.part_in_frame())
    }

    /// What the masks of `shapes` are cut to, or `None` when they are small
    /// enough together to be whole.
    pub(super) fn cut<'b>(&self, shapes: impl Iterator<Item = &'b GlyphShape>) -> Option<Cut> {
        let (width, height) = size(shapes.map(GlyphShape::area).reduce(around)?);
        let whole = MAX_FRAMES * i64::from(self.frame.0) * i64::from(self.frame.1);
        (width.saturating_mul(height) > whole).then(|| self.part_in_frame())
    }
}

#[cfg(test)]
mod tests;
