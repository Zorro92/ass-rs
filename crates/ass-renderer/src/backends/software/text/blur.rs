//! Blurred-text fill pass for the software text layer: build the blurred
//! shadow, border and fill tile (see [`super::blur_layers`]) or reuse a cached
//! one, and composite it at the baseline.

use tiny_skia::Transform;

use crate::pipeline::TextData;

#[cfg(not(feature = "nostd"))]
use super::super::cache::{blur_margin, BlurTile, BlurTileKey, BLUR_TILES};
use super::blur_layers::{render_blurred_tile, BlurredTileSpec};
use super::TextRun;

impl super::super::SoftwareBackend {
    /// Blurred-text pass: build the padded shadow, border and fill tile (or
    /// reuse a cached one) and composite it at `baseline_y`.
    pub(super) fn draw_blurred_text(&mut self, data: &TextData, run: &TextRun) {
        let radius = run.blur_radius.unwrap_or(0.0);
        let edge_blur = run.edge_blur;
        let shaped = &run.shaped;
        let clip_mask = run.clip_mask.as_ref();
        let outline_info = run.outline_info;
        let shadow_info = run.shadow_info;
        let baseline_y = run.baseline_y;

        // Create a temporary pixmap for blurred text. The padding must contain
        // the full Gaussian kernel (~3*sigma), the \be spread, the border and
        // the shadow offset, or they are clipped at the pixmap edge.
        let blur_size = blur_margin(
            radius,
            edge_blur,
            outline_info.map(|(_, wx, wy)| (wx, wy)),
            shadow_info.map(|(_, x, y)| (x, y)),
        );
        let text_width = (shaped.width + blur_size as f32 * 2.0).ceil() as u32;
        let text_height = (shaped.height + blur_size as f32 * 2.0).ceil() as u32;

        // The blurred bitmap is a pure function of the glyph outlines, blur
        // radius and baked colours (screen position is applied at composite),
        // so identical blurred glyphs reuse one bitmap. Clipped layers are
        // not cached; their clip is applied when the bitmap is composited.
        let cache_key = clip_mask.is_none().then(|| BlurTileKey {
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
        });

        let cached = cache_key
            .as_ref()
            .and_then(|k| BLUR_TILES.with(|c| c.borrow().get(k).cloned()));

        let tile = if cached.is_some() {
            cached
        } else if let Some(temp_pixmap) = render_blurred_tile(
            run,
            &BlurredTileSpec {
                fill: data.color,
                border_under_fill: data.border_under_fill,
                shadow_under_fill: data.shadow_under_fill,
                margin: blur_size,
                size: (text_width, text_height),
            },
        ) {
            let tile = std::sync::Arc::new(BlurTile {
                data: std::sync::Arc::new(temp_pixmap.data().to_vec()),
                width: text_width,
                height: text_height,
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
                // The baseline sits at `blur_size + ascent` inside the tile
                // (see temp_transform), so offset the composite to land that
                // baseline back on `baseline_y`.
                let blend_transform = Transform::from_translate(
                    data.x - blur_size as f32,
                    baseline_y - blur_size as f32 - shaped.ascent,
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
