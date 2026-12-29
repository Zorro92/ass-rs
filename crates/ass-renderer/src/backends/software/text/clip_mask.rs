//! The clip of a text layer drawn on the vector path, as a frame-sized mask.

use tiny_skia::{IntSize, Mask};

use crate::backends::coverage::clip::ClipRect;
use crate::pipeline::TextEffect;

/// A mask of the `frame`-sized picture that keeps what the layer's clip
/// keeps, or `None` for a layer without one.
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
    })?;
    Mask::from_vec(rect.frame_mask(frame), IntSize::from_wh(frame.0, frame.1)?)
}
