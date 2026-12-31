//! A `\p` drawing laid out as one glyph of a text run, as libass does, and
//! the boxes that are drawn like one.
//!
//! libass keeps the drawing's own origin: x counts from the pen, and y = 0
//! sits one bounding-box height (less `\pbo`) above the baseline. The glyph's
//! advance is the bounding-box width, its ascent the bounding-box height less
//! `\pbo`, and its descent `\pbo`. `\pN` divides the coordinates by `2^(N-1)`,
//! and `\fscx`/`\fscy` and the PlayRes-to-frame scale multiply them. The
//! advance, ascent and descent are then rounded to 64ths of a pixel.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec::Vec};
use smallvec::SmallVec;
#[cfg(not(feature = "nostd"))]
use tiny_skia::Point;

use super::clip_shape::level_unit;
use super::DrawingOutline;
use crate::pipeline::outline::{GlyphPlace, PlacedOutline, SourceOutline, UNITS};
use crate::pipeline::shaping::ShapedText;
use crate::utils::to_64ths;

/// A drawing ready to render in place of a run's shaped glyphs.
#[derive(Clone, Debug, Default)]
pub struct DrawingShape {
    /// The drawing, which has no outline if it only takes up room, or the boxes.
    parts: SmallVec<[PlacedOutline; 1]>,
    /// Horizontal advance: the scaled bounding-box width.
    pub advance: f32,
    /// Room besides that, where upright text follows an italic drawing.
    pub room: f32,
    /// Height above the baseline.
    pub ascent: f32,
    /// Depth below the baseline, from `\pbo`.
    pub descent: f32,
}

/// The box behind a glyph.
pub(crate) struct GlyphBox {
    /// The start of the glyph on the baseline.
    pub(crate) pen: Point,
    /// The height of the glyph's line above the baseline.
    pub(crate) ascent: f32,
    /// The way from the pen to the top left corner of the box.
    pub(crate) corner: (f64, f64),
    pub(crate) size: (f64, f64),
}

impl DrawingShape {
    /// Lay out `outline` (in drawing units) at `\p` level `level`, scaled by
    /// `scale` across and down and lowered by `pbo` drawing units.
    #[must_use]
    pub fn new(outline: &DrawingOutline, level: u8, scale: (f64, f64), pbo: f64) -> Self {
        let unit = f64::from(level_unit(i32::from(level)));
        let (scale_x, scale_y) = (scale.0 * unit, scale.1 * unit);
        let descent = (pbo * UNITS).trunc() / UNITS;
        let ascent = (f64::from(outline.bounds.height()) - descent) * scale_y;
        let advance = f64::from(outline.bounds.width()) * scale_x;
        let mut shape = Self {
            parts: SmallVec::new(),
            advance: to_64ths(advance) as f32,
            room: 0.0,
            ascent: to_64ths(ascent) as f32,
            descent: to_64ths(descent * scale_y) as f32,
        };
        shape.parts.push(PlacedOutline {
            outline: outline.outline.clone(),
            place: GlyphPlace {
                scale: (scale_x / UNITS, scale_y / UNITS),
                offset: (0.0, -ascent),
                pen: Point::zero(),
                ascent: shape.ascent,
            },
        });
        shape
    }

    /// A shape with this `advance`, `ascent` and `descent` that `boxes` are
    /// drawn for.
    pub(crate) fn of_boxes(
        boxes: impl IntoIterator<Item = GlyphBox>,
        (advance, ascent, descent): (f32, f32, f32),
    ) -> Self {
        let square = SourceOutline::square();
        let part = |glyph: GlyphBox| PlacedOutline {
            outline: square.clone(),
            place: GlyphPlace {
                scale: (glyph.size.0 / UNITS, glyph.size.1 / UNITS),
                offset: glyph.corner,
                pen: glyph.pen,
                ascent: glyph.ascent,
            },
        };
        Self {
            parts: boxes.into_iter().map(part).collect(),
            advance,
            room: 0.0,
            ascent,
            descent,
        }
    }

    /// The width the drawing takes up on its line.
    pub(crate) fn width(&self) -> f32 {
        self.advance + self.room
    }

    /// What is drawn.
    pub(crate) fn outlines(&self) -> &[PlacedOutline] {
        &self.parts
    }

    /// The run metrics the layout and the backend read in place of shaping.
    #[must_use]
    pub fn shaped(&self) -> ShapedText {
        let (ink_min, ink_max) = self.ink();
        ShapedText {
            glyphs: Vec::new(),
            width: self.advance,
            height: self.ascent + self.descent,
            baseline: self.ascent,
            font_size: self.ascent + self.descent,
            ascent: self.ascent,
            descent: -self.descent,
            ink_min,
            ink_max,
        }
    }

    /// Left and right edge of what is drawn, from the pen.
    pub(crate) fn ink(&self) -> (f32, f32) {
        let columns = self.parts.iter().filter_map(PlacedOutline::columns);
        columns
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .unwrap_or_default()
    }
}
