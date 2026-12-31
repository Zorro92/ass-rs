//! The box of `BorderStyle: 4`, libass's `add_background`: one box in the
//! shadow's colour lies behind the whole event, whose shadows are not drawn.
//!
//! It covers the event's lines with their borders and grows by the shadow's
//! offset on all sides. It is neither turned nor clipped with the text, and
//! only cut to the frame. The style, the colour and the offset are the ones at
//! the end of the event's text.

use tiny_skia::Point;

use super::border::script_shadow;
use super::colors::resolve_run_colors;
use super::types::TextDefaults;
use super::{OwnedStyle, Scales};
use crate::collision::BoundingBox;
use crate::pipeline::drawing::{DrawingShape, GlyphBox};
use crate::pipeline::tag_processor::ProcessedTags;
use crate::pipeline::{DrawPass, IntermediateLayer, TextData, TextEffect};
use crate::renderer::RenderContext;
use crate::utils::Moment;

/// The box of an event, sized apart from the event's place.
pub(super) struct ShadowBox {
    color: [u8; 4],
    /// How far it reaches beyond the event's room on each side, in whole frame
    /// pixels.
    grow: (f32, f32),
}

impl ShadowBox {
    /// The box at a `moment` of an event whose text ends with `tags` in `style`,
    /// if that style has one.
    pub(super) fn of_event(
        tags: &ProcessedTags,
        style: &OwnedStyle,
        defaults: &TextDefaults,
        scales: &Scales,
        moment: Moment,
    ) -> Option<Self> {
        if style.border_style != 4 {
            return None;
        }
        let shadow = script_shadow(tags, defaults);
        let grow = |shadow: f64, scale: f64| (shadow * scale).max(0.0).round() as f32;
        Some(Self {
            color: resolve_run_colors(tags, defaults, moment).shadow,
            grow: (
                grow(shadow.0, scales.border.0),
                grow(shadow.1, scales.border.1),
            ),
        })
    }

    /// The box around the event's `room` as a layer, or `None` when nothing of
    /// it lies in the frame.
    pub(super) fn layer(&self, room: &BoundingBox, context: &RenderContext) -> Option<TextData> {
        let within = |from: f32, size: f32, grow: f32, frame: u32| {
            let frame = frame as f32;
            let start = (from - grow).clamp(0.0, frame);
            (start, (from + size + grow).clamp(0.0, frame) - start)
        };
        let (x, width) = within(room.x, room.width, self.grow.0, context.width());
        let (y, height) = within(room.y, room.height, self.grow.1, context.height());
        if width < 1.0 || height < 1.0 {
            return None;
        }
        let room = GlyphBox {
            pen: Point::zero(),
            ascent: 0.0,
            corner: (0.0, 0.0),
            size: (width.into(), height.into()),
        };
        let shape = DrawingShape::of_boxes([room], (width, 0.0, height));
        Some(TextData::of_shape(
            shape,
            self.color,
            (x.into(), y.into()),
            DrawPass::Shadow,
        ))
    }
}

/// Take the shadow off a layer of an event that has a box instead.
pub(super) fn drop_shadow(layer: &mut IntermediateLayer) {
    if let IntermediateLayer::Text(run) = layer {
        let is_kept = |effect: &mut TextEffect| !matches!(effect, TextEffect::Shadow { .. });
        run.effects.retain(is_kept);
    }
}
