//! Glyph outline rendering with per-glyph path caching.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use crate::utils::RenderError;
use ahash::AHashMap;
use fontdb::{Database as FontDatabase, ID as FontId};
use tiny_skia::Path;

use super::faces::LoadedFace;
use super::outline::glyph_outline;
use super::vertical::turn_transform;
use super::{ShapedText, SyntheticStyle};

/// Glyph rendering context for caching
pub struct GlyphRenderer {
    glyph_cache: AHashMap<GlyphKey, Path>,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct GlyphKey {
    font_id: FontId,
    glyph_id: u32,
    size: u32, // Font size in fixed point (16.16)
    turned: bool,
    synthetic: SyntheticStyle,
}

impl Default for GlyphRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl GlyphRenderer {
    /// Create new glyph renderer
    pub fn new() -> Self {
        Self {
            glyph_cache: AHashMap::new(),
        }
    }

    /// Render shaped text to paths, each glyph from the face it was shaped with,
    /// with `spacing` between characters (the glyphs of a cluster stay together).
    pub fn render_shaped_text(
        &mut self,
        shaped: &ShapedText,
        font_database: &FontDatabase,
        spacing: f32,
    ) -> Result<Vec<Path>, RenderError> {
        let mut loaded: Vec<LoadedFace> = Vec::new();
        for glyph in &shaped.glyphs {
            if !loaded.iter().any(|face| face.id == glyph.font_id) {
                loaded.push(LoadedFace::load(font_database, glyph.font_id)?);
            }
        }
        let faces = loaded
            .iter()
            .map(|face| Ok((face.id, face.ttf()?)))
            .collect::<Result<Vec<_>, RenderError>>()?;

        let mut paths = Vec::new();

        // Render each glyph
        for (glyph, adjusted_x) in shaped.spaced_glyphs(spacing) {
            let size_fixed = (glyph.font_size * 65536.0) as u32; // Convert to 16.16 fixed point
            let key = GlyphKey {
                font_id: glyph.font_id,
                glyph_id: glyph.glyph_id,
                size: size_fixed,
                turned: glyph.turned,
                synthetic: glyph.synthetic,
            };

            // Check cache first
            if let Some(cached_path) = self.glyph_cache.get(&key) {
                // Transform cached path to glyph position
                // y_position is already the baseline position
                let transform = tiny_skia::Transform::from_translate(adjusted_x, glyph.y_position);
                if let Some(transformed) = cached_path.clone().transform(transform) {
                    paths.push(transformed);
                }
                continue;
            }

            let Some((_, font)) = faces.iter().find(|(id, _)| *id == glyph.font_id) else {
                continue;
            };

            let glyph_id = ttf_parser::GlyphId(glyph.glyph_id as u16);
            let scale = glyph.font_size / f32::from(font.units_per_em());
            let path = glyph_outline(font, glyph_id, scale).and_then(|path| {
                let path = glyph.synthetic.apply(path, font, glyph.font_size)?;
                if glyph.turned {
                    path.transform(turn_transform(font, glyph_id, scale))
                } else {
                    Some(path)
                }
            });
            if let Some(path) = path {
                // Cache the base glyph path
                self.glyph_cache.insert(key, path.clone());

                // Transform to position with spacing adjustment
                // y_position is already the baseline position
                let transform = tiny_skia::Transform::from_translate(adjusted_x, glyph.y_position);
                if let Some(transformed) = path.transform(transform) {
                    paths.push(transformed);
                }
            }
        }

        Ok(paths)
    }
}
