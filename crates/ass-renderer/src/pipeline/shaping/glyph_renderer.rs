//! Glyph outline rendering with per-glyph path caching.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use crate::utils::RenderError;
use ahash::AHashMap;
use fontdb::{Database as FontDatabase, ID as FontId};
use tiny_skia::Path;

use super::faces::LoadedFace;
use super::outline::glyph_outline;
use super::vertical::{turn_transform, vertical_advance};
use super::{ShapedText, SyntheticStyle, TextLines};

/// Outlines kept before the cache is dropped, as many as libass keeps: text
/// whose size is animated has new ones in every frame.
const MAX_OUTLINES: usize = 10_000;

/// Glyph rendering context for caching
pub struct GlyphRenderer {
    glyph_cache: AHashMap<GlyphKey, Path>,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct GlyphKey {
    font_id: FontId,
    glyph_id: u32,
    /// The bits of the font size.
    size: u32,
    turned: bool,
    synthetic: SyntheticStyle,
    lines: TextLines,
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
    /// with `spacing` between characters (the glyphs of a cluster stay together)
    /// and the `lines` drawn along the text.
    pub fn render_shaped_text(
        &mut self,
        shaped: &ShapedText,
        font_database: &FontDatabase,
        spacing: f32,
        lines: TextLines,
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
            let key = GlyphKey {
                font_id: glyph.font_id,
                glyph_id: glyph.glyph_id,
                size: glyph.font_size.to_bits(),
                turned: glyph.turned,
                synthetic: glyph.synthetic,
                lines,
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
            let advance = if glyph.turned {
                vertical_advance(font, glyph_id)
            } else {
                font.glyph_hor_advance(glyph_id).map_or(0.0, f32::from)
            };
            let path = lines.add_to(path, font, advance * scale, scale);
            if let Some(path) = path {
                // Cache the base glyph path
                if self.glyph_cache.len() >= MAX_OUTLINES {
                    self.glyph_cache.clear();
                }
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

#[cfg(test)]
mod tests {
    use super::{GlyphRenderer, TextLines, MAX_OUTLINES};
    use crate::pipeline::font_set::FontSet;
    use crate::pipeline::shaping::shape_text;

    #[test]
    fn outlines_of_an_animated_size_do_not_pile_up() {
        let fonts = FontSet::system();
        let mut shaped = shape_text("i", "Arial", 20.0, &fonts).expect("shape");
        let mut renderer = GlyphRenderer::new();
        for step in 0..MAX_OUTLINES + 5 {
            shaped.glyphs[0].font_size = 20.0 + step as f32 / 64.0;
            let outlines = renderer
                .render_shaped_text(&shaped, fonts.database(), 0.0, TextLines::default())
                .expect("render");
            assert_eq!(outlines.len(), 1);
        }
        assert_eq!(renderer.glyph_cache.len(), 5);
    }
}
