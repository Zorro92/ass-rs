//! The clip rectangle of an event: its `\clip`/`\iclip`, cut to a `Scroll`
//! effect's band.

use super::super::transition::Transition;
use super::types::RunCtx;
use crate::pipeline::TextEffect;

/// The event's `\clip`/`\iclip` rectangle in screen pixels, cut on top and
/// bottom to a `Scroll` effect's band as libass cuts it (the band rounded
/// to whole pixels; the whole frame width when there is no `\clip`).
pub(super) fn clip_effect(ctx: &RunCtx) -> Option<TextEffect> {
    let (scale_x, scale_y) = ctx.scales.frame;
    let band = match ctx.transition {
        Some(Transition::Scroll { top, bottom, .. }) => {
            let row = |y: f64| ctx.scales.row(y).round() as f32;
            Some((row(top), row(bottom)))
        }
        _ => None,
    };
    let clip = ctx.clip.as_ref().map(|clip| TextEffect::Clip {
        x1: (f64::from(clip.x1) * scale_x) as f32,
        y1: (f64::from(clip.y1) * scale_y) as f32,
        x2: (f64::from(clip.x2) * scale_x) as f32,
        y2: (f64::from(clip.y2) * scale_y) as f32,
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
