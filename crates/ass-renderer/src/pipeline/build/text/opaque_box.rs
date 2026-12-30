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
    pub(super) font_scale: (f32, f32),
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
        let (scale_x, scale_y) = (f64::from(scale_x), f64::from(scale_y));
        let grow_x = (f64::from(self.border.width.0) * scale_x).max(1.0);
        let grow_y = (f64::from(self.border.width.1) * scale_y).max(1.0);
        let boxes = self.cells().into_iter().map(|cell| {
            let height = f64::from(cell.ascent + cell.descent) * scale_y;
            GlyphBox {
                pen: cell.pen,
                ascent: cell.ascent,
                corner: (-grow_x, -grow_y - f64::from(cell.ascent)),
                size: (
                    f64::from(cell.width).mul_add(scale_x, 2.0 * grow_x),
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

    /// The cells of the run's glyphs; a drawing is one glyph.
    fn cells(&self) -> Vec<Cell> {
        if let Some(drawing) = &self.text.drawing {
            return Vec::from([Cell {
                pen: Point::zero(),
                width: drawing.advance,
                ascent: drawing.ascent,
                descent: drawing.descent,
            }]);
        }
        let spacing = self.text.spacing;
        let fay = self.text.effects.iter().find_map(|effect| match effect {
            TextEffect::Shear { y, .. } => Some(*y),
            _ => None,
        });
        self.shaped
            .pens(spacing, (0.0, fay.unwrap_or(0.0)))
            .map(|(glyph, pen)| Cell {
                pen,
                width: glyph.x_advance + spacing,
                ascent: glyph.ascent,
                descent: -glyph.descent,
            })
            .collect()
    }
}
