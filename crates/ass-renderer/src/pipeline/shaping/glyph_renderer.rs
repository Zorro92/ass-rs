//! Glyph outline rendering with per-glyph path caching.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use crate::pipeline::font_set::FontSet;
use crate::pipeline::outline::{GlyphPlace, PlacedOutline, SourceOutline};
use crate::utils::RenderError;
use ahash::AHashMap;
use fontdb::ID as FontId;
use tiny_skia::{Path, Point};

use super::faces::LoadedFace;
use super::source::source_outline;
use super::{ShapedGlyph, ShapedText, SyntheticStyle, TextLines};

/// Outlines kept before the cache is dropped, as many as libass keeps.
const MAX_OUTLINES: usize = 10_000;

/// Glyph rendering context for caching
pub struct GlyphRenderer {
    /// The outlines, `None` for glyphs that draw nothing.
    glyph_cache: AHashMap<GlyphKey, Option<Arc<SourceOutline>>>,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct GlyphKey {
    font_id: FontId,
    glyph_id: u32,
    /// Whether the outline is in font units.
    of_font: bool,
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
        fonts: &FontSet,
        spacing: f32,
        lines: TextLines,
    ) -> Result<Vec<Path>, RenderError> {
        let mut paths = Vec::with_capacity(shaped.glyphs.len());
        for (glyph, pen) in shaped.pens(spacing, 0.0, 0.0) {
            paths.extend(self.placed(glyph, pen, fonts, lines)?.path());
        }
        Ok(paths)
    }

    /// The outline of `glyph` with the `lines` along it, where it goes when it
    /// starts at `pen`.
    pub(crate) fn placed(
        &mut self,
        glyph: &ShapedGlyph,
        pen: Point,
        fonts: &FontSet,
        lines: TextLines,
    ) -> Result<PlacedOutline, RenderError> {
        Ok(PlacedOutline {
            outline: self.outline(glyph, fonts, lines)?,
            place: GlyphPlace {
                scale: glyph.size.units(),
                offset: (0.0, 0.0),
                pen,
                ascent: glyph.ascent,
            },
        })
    }

    /// The outline of `glyph`, with the `lines` along it, or `None`
    /// when nothing is drawn for it.
    fn outline(
        &mut self,
        glyph: &ShapedGlyph,
        fonts: &FontSet,
        lines: TextLines,
    ) -> Result<Option<Arc<SourceOutline>>, RenderError> {
        let key = GlyphKey {
            font_id: glyph.font_id,
            glyph_id: glyph.glyph_id,
            of_font: glyph.size.is_of_font(),
            turned: glyph.turned,
            synthetic: glyph.synthetic,
            lines,
        };
        let outline = match self.glyph_cache.get(&key) {
            Some(outline) => outline.clone(),
            None => {
                let face = LoadedFace::load(fonts, glyph.font_id)?;
                let font = face.shaping_font(fonts)?;
                let outline = source_outline(glyph, &face.ttf()?, &font, lines).map(Arc::new);
                if self.glyph_cache.len() >= MAX_OUTLINES {
                    self.glyph_cache.clear();
                }
                self.glyph_cache.insert(key, outline.clone());
                outline
            }
        };
        Ok(outline)
    }
}

#[cfg(test)]
mod tests {
    use super::{GlyphRenderer, TextLines, MAX_OUTLINES};
    use crate::pipeline::font_set::FontSet;
    use crate::pipeline::shaping::{shape_text, GlyphSize};

    #[test]
    fn an_animated_size_needs_one_outline() {
        let fonts = FontSet::system();
        let mut renderer = GlyphRenderer::new();
        let mut width = |size: f32| {
            let shaped = shape_text("i", "Arial", size, &fonts).expect("shape");
            let outlines = renderer
                .render_shaped_text(&shaped, &fonts, 0.0, TextLines::default())
                .expect("render");
            outlines[0].bounds().width()
        };
        let (small, large) = (width(20.0), width(80.0));
        assert!((large - 4.0 * small).abs() < 1e-3, "{small} and {large}");
        assert_eq!(renderer.glyph_cache.len(), 1);
    }

    #[test]
    fn outlines_at_a_size_of_zero_are_others() {
        let fonts = FontSet::system();
        let mut renderer = GlyphRenderer::new();
        let mut width = |size: GlyphSize| {
            let shaped = shape_text("i", "Arial", size, &fonts).expect("shape");
            let glyph = &shaped.glyphs[0];
            let outline = renderer.outline(glyph, &fonts, TextLines::default());
            let outline = outline.expect("render").expect("ink");
            let [left, _, right, _] = outline.whole().bounds().expect("bounds");
            right - left
        };
        assert!(width(20.0.into()) > 2 * width(GlyphSize::scaled(0.0, (1.0, 1.0))));
    }

    #[test]
    fn outlines_do_not_pile_up() {
        let fonts = FontSet::system();
        let shaped = shape_text("i", "Arial", 20.0, &fonts).expect("shape");
        let mut renderer = GlyphRenderer::new();
        let mut glyph = shaped.glyphs[0].clone();
        for index in 0..MAX_OUTLINES + 5 {
            glyph.glyph_id = index as u32;
            let outline = renderer.outline(&glyph, &fonts, TextLines::default());
            assert!(outline.is_ok());
        }
        assert_eq!(renderer.glyph_cache.len(), 5);
    }
}
