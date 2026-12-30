//! The opaque boxes of `BorderStyle: 3`, in place of a run's border.
//!
//! As in libass, every glyph gets a box: as wide as its advance and letter
//! spacing, as tall as its font's ascent and descent, and grown by the
//! border. The boxes are turned, sheared, clipped and blurred like the text,
//! and the shadow of such a run is the shadow of its boxes.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use tiny_skia::Point;

use super::border::RunBorder;
use crate::pipeline::drawing::{DrawingShape, GlyphBox};
use crate::pipeline::shaping::ShapedText;
use crate::pipeline::{TextData, TextEffect};

/// A run to put boxes behind.
pub(super) struct BoxedRun<'a> {
    /// The run's text layer, with its effects as the script gives them.
    pub(super) text: &'a TextData,
    pub(super) shaped: &'a ShapedText,
    pub(super) border: &'a RunBorder,
    /// `\fscx` and `\fscy`, as fractions.
    pub(super) font_scale: (f64, f64),
}

/// The room one glyph takes.
struct Cell {
    /// The start of the glyph on the baseline.
    pen: Point,
    width: f32,
    ascent: f32,
    descent: f32,
}

impl BoxedRun<'_> {
    /// The boxes behind the run, or `None` for a run without a border and a
    /// shadow.
    pub(super) fn boxes(&self) -> Option<DrawingShape> {
        let RunBorder { width, shadow, .. } = self.border;
        let is_seen = width.0 > 0.0 || width.1 > 0.0 || *shadow != (0.0, 0.0);
        is_seen.then(|| self.box_shape())
    }

    /// The run's boxes.
    ///
    /// Like VSFilter, libass scales the boxes by `\fscx`/`\fscy` although the
    /// advance, ascent and descent already are, and grows them by a pixel at
    /// least, so that they leave no gaps.
    fn box_shape(&self) -> DrawingShape {
        let (scale_x, scale_y) = self.font_scale;
        let across = self.border.width.0 / self.text.pixel_aspect;
        let grow_x = (across * scale_x).max(1.0);
        let grow_y = (self.border.width.1 * scale_y).max(1.0);
        let boxes = self.cells().into_iter().map(|cell| {
            let height = f64::from(cell.ascent + cell.descent) * scale_y;
            GlyphBox {
                pen: cell.pen,
                ascent: cell.ascent,
                corner: (-grow_x, -grow_y - f64::from(cell.ascent)),
                size: (
                    f64::from(cell.width) * scale_x + 2.0 * grow_x,
                    height + 2.0 * grow_y,
                ),
            }
        });
        let advance = match &self.text.drawing {
            Some(drawing) => drawing.advance,
            None => self.shaped.spaced_width(self.text.spacing),
        };
        let descent = self.shaped.height - self.shaped.baseline;
        let room = (advance, self.shaped.baseline, descent);
        DrawingShape::of_boxes(boxes, room)
    }

    /// The cells of the run's glyphs; a drawing is one glyph, or none if it
    /// cannot be read.
    fn cells(&self) -> Vec<Cell> {
        if let Some(drawing) = &self.text.drawing {
            let cell = |_| Cell {
                pen: Point::zero(),
                width: drawing.advance,
                ascent: drawing.ascent,
                descent: drawing.descent,
            };
            return drawing.outlines().iter().map(cell).collect();
        }
        let spacing = self.text.spacing;
        let climb = self.text.effects.iter().find_map(|effect| match effect {
            TextEffect::Shear(shear) => Some(shear.climb()),
            _ => None,
        });
        self.shaped
            .pens(spacing, climb.unwrap_or(0.0), self.text.view.pen.1)
            .map(|(glyph, pen)| Cell {
                pen,
                width: glyph.x_advance + spacing,
                ascent: glyph.ascent,
                descent: -glyph.descent,
            })
            .collect()
    }
}
