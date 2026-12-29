//! The clips of a text layer drawn on the vector path, as a frame-sized mask.

use tiny_skia::{IntSize, Mask};

use super::super::clip_masks::clip_mask;
use crate::backends::coverage::clip::ClipRect;
use crate::pipeline::TextEffect;

/// A mask of the `frame`-sized picture that keeps what the layer's clips
/// keep, or `None` for a layer without one.
pub(super) fn frame_clip_mask(effects: &[TextEffect], frame: (u32, u32)) -> Option<Mask> {
    let rect = effects.iter().find_map(|effect| match effect {
        TextEffect::Clip {
            x1,
            y1,
            x2,
            y2,
            inverse,
        } => Some(ClipRect::from_corners(*x1, *y1, *x2, *y2, *inverse)),
        _ => None,
    });
    let shape = effects.iter().find_map(|effect| match effect {
        TextEffect::ClipDrawing(shape) => Some(shape),
        _ => None,
    });
    if rect.is_none() && shape.is_none() {
        return None;
    }
    let mut mask = rect.map_or_else(
        || vec![255; frame.0 as usize * frame.1 as usize],
        |rect| rect.frame_mask(frame),
    );
    if let Some(shape) = shape {
        clip_mask(shape, frame).clip_frame_mask(&mut mask, frame, shape.inverse);
    }
    Mask::from_vec(mask, IntSize::from_wh(frame.0, frame.1)?)
}
