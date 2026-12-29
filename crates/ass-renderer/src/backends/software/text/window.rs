//! The part of a run's masks that can reach the frame.
//!
//! A mask is rasterized whole when it can be, so it serves the run wherever
//! it moves. Of a run many times larger than the frame, such as a letter that
//! is zoomed into, only this part is, which bounds the memory and the time it
//! takes. libass rasterizes all of it, or nothing when memory runs out.

use tiny_skia::Path;

use crate::backends::be_blur;
use crate::backends::coverage::{ops::Positioned, CoverageTile, PixelArea};

use super::effects::RunEffects;

/// How many times the frame's pixels a mask may have to be kept whole.
const MAX_FRAMES: i64 = 4;

/// A frame around the pixel that a run's masks are placed from.
pub(super) struct Window {
    /// The pixels that show in the frame, themselves, blurred or as shadow.
    area: PixelArea,
    /// The pixels of the largest mask that is kept whole.
    whole: i64,
}

impl Window {
    /// The window of a `frame`-sized picture for a run placed from `pixel`.
    pub(super) fn new(run: &RunEffects, pixel: (i32, i32), frame: (u32, u32)) -> Self {
        let frame = (
            i32::try_from(frame.0).unwrap_or(i32::MAX),
            i32::try_from(frame.1).unwrap_or(i32::MAX),
        );
        let edge = be_blur::padding(run.edge_blur) as i32 + 1;
        let (shadow_x, shadow_y) = run.shadow.map_or((0.0, 0.0), |(_, x, y)| (x, y));
        let along = |pixel: i32, size: i32, shadow: f32, blur: f32| {
            let spread = (blur * 3.0).ceil() as i32 + edge;
            let shadow = (shadow.ceil() as i32).clamp(-size, size);
            let start = 0_i32.saturating_sub(pixel).saturating_sub(spread);
            let end = size.saturating_sub(pixel).saturating_add(spread);
            (
                start.saturating_sub(shadow.max(0)),
                end.saturating_sub(shadow.min(0)),
            )
        };
        let (left, right) = along(pixel.0, frame.0, shadow_x, run.blur.0);
        let (top, bottom) = along(pixel.1, frame.1, shadow_y, run.blur.1);
        Self {
            area: (left, top, right, bottom),
            whole: MAX_FRAMES * i64::from(frame.0) * i64::from(frame.1),
        }
    }

    /// Whether masks cut to the area `cut` have all that shows in this window.
    pub(super) fn shows(&self, cut: Option<PixelArea>) -> bool {
        cut.is_none_or(|cut| cut == self.area)
    }

    /// The area that masks of `outlines` are cut to, or `None` when they are
    /// small enough to be whole.
    pub(super) fn cut<'a>(
        &self,
        outlines: impl IntoIterator<Item = &'a Path>,
    ) -> Option<PixelArea> {
        let is_large = |outline: &Path| {
            let (left, top, right, bottom) = CoverageTile::area(outline);
            let pixels = |from: i32, to: i32| i64::from(to) - i64::from(from);
            pixels(left, right).saturating_mul(pixels(top, bottom)) > self.whole
        };
        outlines.into_iter().any(is_large).then_some(self.area)
    }
}

/// The coverage of `outline`, or of what lies in the area `cut`.
pub(super) fn rasterize(outline: &Path, cut: Option<PixelArea>) -> Option<Positioned> {
    let whole = CoverageTile::area(outline);
    let area = cut.map_or(whole, |cut| {
        (
            whole.0.max(cut.0),
            whole.1.max(cut.1),
            whole.2.min(cut.2),
            whole.3.min(cut.3),
        )
    });
    if area.0 >= area.2 || area.1 >= area.3 {
        return None;
    }
    CoverageTile::rasterize_within(outline, area)
}

#[cfg(test)]
mod tests;
