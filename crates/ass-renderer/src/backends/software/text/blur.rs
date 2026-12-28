//! Blurred-text fill pass for the software text layer: build the blurred
//! shadow, border and fill tile (see [`super::blur_layers`]) or reuse a cached
//! one, and composite it at the baseline.

use tiny_skia::Transform;

use crate::pipeline::TextData;

#[cfg(not(feature = "nostd"))]
use super::super::cache::{blur_margin, transform_key, BlurTile, BlurTileKey, BLUR_TILES};
use super::blur_layers::{render_blurred_tile, BlurredTile, BlurredTileSpec};
use super::TextRun;

impl super::super::SoftwareBackend {
    /// Blurred-text pass: build the padded shadow, border and fill tile (or
    /// reuse a cached one) and composite it at `baseline_y`.
    pub(super) fn draw_blurred_text(&mut self, data: &TextData, run: &TextRun) {
        let radius = run.blur_radius.unwrap_or(0.0);
        let edge_blur = run.edge_blur;
        let clip_mask = run.clip_mask.as_ref();
        let outline_info = run.outline_info;
        let shadow_info = run.shadow_info;
        let baseline_y = run.baseline_y;

        // The tile's margin must contain the full Gaussian kernel (~3*sigma),
        // the \be spread, the border and the shadow offset, or they are
        // clipped at the tile edge.
        let blur_size = blur_margin(
            radius,
            edge_blur,
            outline_info.map(|(_, wx, wy)| (wx, wy)),
            shadow_info.map(|(_, x, y)| (x, y)),
        );
        let local = run.base_transform.post_translate(-data.x, -baseline_y);

        // The blurred bitmap is a pure function of the glyph outlines, their
        // local transform, the blur radius and the baked colours (screen
        // position is applied at composite), so identical blurred glyphs
        // reuse one bitmap. Clipped layers are not cached (their clip is
        // applied when the bitmap is composited), nor are `\frx`/`\fry`
        // layers, whose projection the key does not describe.
        let cacheable = clip_mask.is_none() && !has_3d_rotation(data);
        let cache_key = cacheable.then(|| BlurTileKey {
            text: data.text.clone(),
            font: data.font_family.clone(),
            size: data.font_size.to_bits(),
            spacing: data.spacing.to_bits(),
            bold: run.bold,
            italic: run.italic,
            blur: radius.to_bits(),
            edge_blur,
            fill: data.color,
            outline: outline_info.map(|(c, wx, wy)| (wx.to_bits(), wy.to_bits(), c)),
            shadow: shadow_info.map(|(c, x, y)| (c, x.to_bits(), y.to_bits())),
            under_fill: (data.border_under_fill, data.shadow_under_fill),
            karaoke: run
                .karaoke_info
                .map(|(progress, style, secondary)| (progress.to_bits(), style, secondary)),
            transform: transform_key(local),
        });

        let cached = cache_key
            .as_ref()
            .and_then(|k| BLUR_TILES.with(|c| c.borrow().get(k).cloned()));

        let tile = if cached.is_some() {
            cached
        } else if let Some(BlurredTile { pixmap, offset }) = render_blurred_tile(
            run,
            &BlurredTileSpec {
                fill: data.color,
                border_under_fill: data.border_under_fill,
                shadow_under_fill: data.shadow_under_fill,
                margin: blur_size,
                local,
            },
        ) {
            let tile = std::sync::Arc::new(BlurTile {
                data: std::sync::Arc::new(pixmap.data().to_vec()),
                width: pixmap.width(),
                height: pixmap.height(),
                offset,
            });
            if let Some(key) = cache_key {
                BLUR_TILES.with(|c| {
                    let mut map = c.borrow_mut();
                    // Bound memory: drop the cache wholesale if it grows large
                    // (a varied blurred scene) rather than leak.
                    if map.len() >= 512 {
                        map.clear();
                    }
                    map.insert(key, tile.clone());
                });
            }
            Some(tile)
        } else {
            None
        };

        // Draw the (cached or freshly rendered) blurred bitmap. Use baseline_y
        // (the same vertical origin as the sharp path) so the blurred glyphs
        // land on the text rather than floating above it as a halo.
        if let Some(tile) = tile {
            if let Some(pixref) =
                tiny_skia::PixmapRef::from_bytes(tile.data.as_slice(), tile.width, tile.height)
            {
                // The tile's offset is relative to the run's anchor, its pen
                // start on the baseline.
                let blend_transform = Transform::from_translate(
                    data.x + tile.offset.0 as f32,
                    baseline_y + tile.offset.1 as f32,
                );
                let paint = tiny_skia::PixmapPaint {
                    blend_mode: tiny_skia::BlendMode::SourceOver,
                    ..Default::default()
                };
                // The clip mask is frame-sized, so it applies here, to the
                // whole blurred result (shadow and border too, as in libass),
                // and not inside the smaller temp pixmap.
                self.pixmap
                    .draw_pixmap(0, 0, pixref, &paint, blend_transform, clip_mask);
            }
        }
    }
}

/// Whether the run has an `\frx`/`\fry` rotation, whose glyphs are projected
/// rather than placed with an affine transform.
fn has_3d_rotation(data: &TextData) -> bool {
    data.effects.iter().any(|effect| {
        matches!(effect, crate::pipeline::TextEffect::Rotation { x, y, .. } if *x != 0.0 || *y != 0.0)
    })
}
