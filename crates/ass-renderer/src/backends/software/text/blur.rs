//! Blurred-text fill pass for the software text layer: build the blurred
//! shadow, border and fill masks (see [`super::blur_layers`]) or reuse cached
//! ones, paint them in the run's colours and composite the tile at the
//! baseline.

use std::rc::Rc;

use crate::pipeline::TextData;

use super::super::cache::blur_margin;
use super::blur_cache::{cached_masks, store_masks, BlurMaskKey};
use super::blur_layers::{render_blurred_masks, BlurMasks, BlurredTileSpec};
use super::blur_paint::{painted, BlurEffects};
use super::TextRun;

impl super::super::SoftwareBackend {
    /// Blurred-text pass: get the run's blurred masks (cached, or rasterized
    /// and blurred now), paint them and composite the tile at `baseline_y`.
    pub(super) fn draw_blurred_text(&mut self, data: &TextData, run: &TextRun) {
        let effects = BlurEffects {
            radius: run.blur_radius,
            edge_blur: run.edge_blur,
            outline: run.outline_info,
            shadow: run.shadow_info,
            karaoke: run.karaoke_info,
        };
        let Some(masks) = blurred_masks(self.fonts.id(), data, run, &effects) else {
            return;
        };
        let Some(tile) = painted(&masks, effects.colours(data.color)) else {
            return;
        };
        let origin = (
            data.x + masks.offset.0 as f32,
            run.baseline_y + masks.offset.1 as f32,
        );
        self.draw_blurred_tile(&tile, origin, run.clip_mask.as_ref());
    }
}

/// The run's blurred masks, from the cache or rasterized and blurred now.
///
/// The masks depend only on the glyph outlines (of a family in the font set
/// with id `fonts`), their local transform, the blur and the border and shadow
/// geometry, so they are cached apart from
/// colours and screen position; a clip is applied when the painted tile is
/// composited. `\frx`/`\fry` runs are not cached: the key does not describe
/// their projection.
fn blurred_masks(
    fonts: u64,
    data: &TextData,
    run: &TextRun,
    effects: &BlurEffects,
) -> Option<Rc<BlurMasks>> {
    let local = run.base_transform.post_translate(-data.x, -run.baseline_y);
    let key = (!has_3d_rotation(data))
        .then(|| BlurMaskKey::new(fonts, data, (run.bold, run.italic), effects, local));
    if let Some(masks) = key.as_ref().and_then(cached_masks) {
        return Some(masks);
    }
    let margin = blur_margin(
        run.blur_radius.unwrap_or(0.0),
        run.edge_blur,
        run.outline_info.map(|(_, wx, wy)| (wx, wy)),
        run.shadow_info.map(|(_, x, y)| (x, y)),
    );
    let spec = BlurredTileSpec {
        border_under_fill: data.border_under_fill,
        shadow_under_fill: data.shadow_under_fill,
        margin,
        spacing: data.spacing,
        local,
    };
    let masks = Rc::new(render_blurred_masks(run, &spec)?);
    if let Some(key) = key {
        store_masks(key, Rc::clone(&masks));
    }
    Some(masks)
}

/// Whether the run has an `\frx`/`\fry` rotation, whose glyphs are projected
/// rather than placed with an affine transform.
fn has_3d_rotation(data: &TextData) -> bool {
    data.effects.iter().any(|effect| {
        matches!(effect, crate::pipeline::TextEffect::Rotation { x, y, .. } if *x != 0.0 || *y != 0.0)
    })
}
