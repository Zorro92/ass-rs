//! The clip rectangle of a run: its `\clip`/`\iclip`, cut to a `Scroll`
//! effect's band.

use super::super::transition::Transition;
use super::types::RunCtx;
use crate::pipeline::{tag_processor::ProcessedTags, TextEffect};

/// The run's `\clip`/`\iclip` rectangle in screen pixels, cut on top and
/// bottom to a `Scroll` effect's band as libass cuts it (the band rounded
/// to whole pixels; the whole frame width when there is no `\clip`).
pub(super) fn clip_effect(tags: &ProcessedTags, ctx: &RunCtx) -> Option<TextEffect> {
    let (scale_x, scale_y) = (ctx.scale_x, ctx.scale_y);
    let band = match ctx.transition {
        Some(Transition::Scroll { top, bottom, .. }) => {
            Some(((top * scale_y).round(), (bottom * scale_y).round()))
        }
        _ => None,
    };
    let clip = tags.clip.as_ref().map(|clip| TextEffect::Clip {
        x1: clip.x1 * scale_x,
        y1: clip.y1 * scale_y,
        x2: clip.x2 * scale_x,
        y2: clip.y2 * scale_y,
        inverse: clip.inverse,
    });
    match (clip, band) {
        (
            Some(TextEffect::Clip {
                x1,
                y1,
                x2,
                y2,
                inverse,
            }),
            Some((band_top, band_bottom)),
        ) => Some(TextEffect::Clip {
            x1,
            y1: y1.max(band_top),
            x2,
            y2: y2.min(band_bottom),
            inverse,
        }),
        (None, Some((band_top, band_bottom))) => Some(TextEffect::Clip {
            x1: 0.0,
            y1: band_top,
            x2: ctx.context.width() as f32,
            y2: band_bottom,
            inverse: false,
        }),
        (clip, _) => clip,
    }
}
