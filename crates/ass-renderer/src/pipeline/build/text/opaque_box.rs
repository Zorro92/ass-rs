//! The opaque boxes of `BorderStyle: 3`, as layers of their own behind an
//! event's text.
//!
//! As in libass, every glyph gets a box: as wide as its advance and letter
//! spacing, as tall as its font's ascent and descent, and grown by the
//! border. The boxes are turned, sheared, clipped and blurred like the text,
//! and the shadow of such a run is the shadow of its boxes. All the shadows of
//! an event lie under all its boxes, and those under all its text, so a box
//! never covers the text of a neighbouring run or line.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};

use smallvec::SmallVec;
use tiny_skia::{PathBuilder, Rect};

use super::border::RunBorder;
use crate::pipeline::shaping::ShapedText;
use crate::pipeline::{drawing::DrawingShape, IntermediateLayer, TextData, TextEffect};

/// A run to put a box behind.
pub(super) struct BoxedRun<'a> {
    /// The run's text layer, with its effects as the script gives them.
    pub(super) text: &'a TextData,
    pub(super) shaped: &'a ShapedText,
    pub(super) border: &'a RunBorder,
    /// Drawn width over shaped width.
    pub(super) stretch: f32,
    /// `\fscx` and `\fscy`, as fractions.
    pub(super) font_scale: (f32, f32),
}

/// The boxes of an event and their shadows.
#[derive(Default)]
pub(super) struct BoxLayers {
    shadows: Vec<IntermediateLayer>,
    boxes: Vec<IntermediateLayer>,
}

impl BoxLayers {
    /// Add the box of `run`, when it has a border, and the box's shadow, when
    /// it has one.
    pub(super) fn add_run(&mut self, run: &BoxedRun) {
        let border = run.border;
        let bordered = border.width.0 > 0.0 || border.width.1 > 0.0;
        let shadowed = border.shadow.0 != 0.0 || border.shadow.1 != 0.0;
        if !bordered && !shadowed {
            return;
        }
        let Some(shape) = run.box_shape() else {
            return;
        };
        if shadowed {
            let mut shadow = run.layer(shape.clone(), [0; 4]);
            shadow.effects.push(TextEffect::Shadow {
                color: border.shadow_color,
                x_offset: border.shadow.0,
                y_offset: border.shadow.1,
            });
            self.shadows.push(IntermediateLayer::Text(shadow));
        }
        if bordered {
            let boxes = run.layer(shape, border.outline_color);
            self.boxes.push(IntermediateLayer::Text(boxes));
        }
    }

    /// The event's layers in drawing order, with `text` on top.
    pub(super) fn under(self, text: Vec<IntermediateLayer>) -> Vec<IntermediateLayer> {
        let mut layers = self.shadows;
        layers.extend(self.boxes);
        layers.extend(text);
        layers
    }
}

/// The room one glyph takes, from the start of its run and the baseline.
struct Cell {
    x: f32,
    y: f32,
    width: f32,
    ascent: f32,
    descent: f32,
}

impl BoxedRun<'_> {
    /// The run's boxes as one outline, `None` when the run is scaled away.
    ///
    /// Like VSFilter, libass scales the boxes by `\fscx`/`\fscy` although the
    /// advance, ascent and descent already are, and grows them by a pixel at
    /// least, so that they leave no gaps.
    fn box_shape(&self) -> Option<DrawingShape> {
        let (scale_x, scale_y) = self.font_scale;
        if scale_x == 0.0 || scale_y == 0.0 {
            return None;
        }
        let grow_x = (self.border.width.0 * scale_x).max(1.0);
        let grow_y = (self.border.width.1 * scale_y).max(1.0);
        let mut outline = PathBuilder::new();
        for cell in self.cells() {
            let height = (cell.ascent + cell.descent) * scale_y;
            if let Some(rect) = Rect::from_xywh(
                cell.x - grow_x,
                cell.y - cell.ascent - grow_y,
                cell.width * scale_x + 2.0 * grow_x,
                height + 2.0 * grow_y,
            ) {
                outline.push_rect(rect);
            }
        }
        let advance = match &self.text.drawing {
            Some(drawing) => drawing.advance,
            None => self.shaped.spaced_width(self.text.spacing) * self.stretch,
        };
        Some(DrawingShape::placed(
            outline.finish()?,
            advance,
            self.shaped.baseline,
            self.shaped.height - self.shaped.baseline,
        ))
    }

    /// The cells of the run's glyphs; a drawing is one glyph.
    fn cells(&self) -> Vec<Cell> {
        if let Some(drawing) = &self.text.drawing {
            return Vec::from([Cell {
                x: 0.0,
                y: 0.0,
                width: drawing.advance,
                ascent: drawing.ascent,
                descent: drawing.descent,
            }]);
        }
        let spacing = self.text.spacing;
        self.shaped
            .spaced_glyphs(spacing)
            .map(|(glyph, x)| Cell {
                x: x * self.stretch,
                y: glyph.y_position,
                width: (glyph.x_advance + spacing) * self.stretch,
                ascent: glyph.ascent,
                descent: -glyph.descent,
            })
            .collect()
    }

    /// A layer that draws `shape` in `color` where the run is, turned,
    /// sheared, clipped and blurred like it.
    fn layer(&self, shape: DrawingShape, color: [u8; 4]) -> TextData {
        let effects: SmallVec<_> = self
            .text
            .effects
            .iter()
            .filter(|effect| {
                matches!(
                    effect,
                    TextEffect::Rotation { .. }
                        | TextEffect::Shear { .. }
                        | TextEffect::Clip { .. }
                        | TextEffect::ClipDrawing(_)
                        | TextEffect::Blur { .. }
                        | TextEffect::EdgeBlur { .. }
                )
            })
            .cloned()
            .collect();
        let mut layer = TextData {
            text: String::new(),
            font_family: String::new(),
            font_size: self.shaped.height,
            color,
            x: self.text.x,
            y: self.text.y,
            effects,
            spacing: 0.0,
            kerning: false,
            border_under_fill: true,
            shadow_under_fill: true,
            drawing: Some(shape),
        };
        super::super::SoftwarePipeline::fit_effects_to_drawing(&mut layer, self.font_scale);
        layer
    }
}
