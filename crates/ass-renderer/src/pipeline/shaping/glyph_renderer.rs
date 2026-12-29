//! Glyph outline rendering with per-glyph path caching.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use crate::utils::RenderError;
use ahash::AHashMap;
use fontdb::{Database as FontDatabase, ID as FontId};
use tiny_skia::{Path, Point};

use super::faces::LoadedFace;
use super::hinted_advance::outline_steps;
use super::outline::glyph_outline;
use super::placed_outline::PlacedOutline;
use super::vertical::{turn_transform, vertical_advance};
use super::{ShapedGlyph, ShapedText, SyntheticStyle, TextLines};

/// Outlines kept before the cache is dropped, as many as libass keeps: text
/// whose size is animated has new ones in every frame.
const MAX_OUTLINES: usize = 10_000;

/// Glyph rendering context for caching
pub struct GlyphRenderer {
    /// The outlines with their units, `None` for glyphs that draw nothing.
    glyph_cache: AHashMap<GlyphKey, Option<(Path, f32)>>,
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
        let outlines = self.outlines(shaped.pens(spacing, (0.0, 0.0)), font_database, lines)?;
        let paths = outlines.into_iter().filter_map(PlacedOutline::into_path);
        Ok(paths.collect())
    }

    /// The outlines of `glyphs`, each at the pen it comes with, with the
    /// `lines` along them.
    pub(crate) fn outlines<'a>(
        &mut self,
        glyphs: impl Iterator<Item = (&'a ShapedGlyph, Point)>,
        fonts: &FontDatabase,
        lines: TextLines,
    ) -> Result<Vec<PlacedOutline>, RenderError> {
        let mut outlines = Vec::with_capacity(glyphs.size_hint().1.unwrap_or(0));
        for (glyph, pen) in glyphs {
            outlines.extend(self.outline(glyph, pen, fonts, lines)?);
        }
        Ok(outlines)
    }

    /// The first of these outlines in the order of the text, which is not the
    /// one furthest to the left in right-to-left text.
    pub(crate) fn first_outline<'a>(
        &mut self,
        glyphs: impl Iterator<Item = (&'a ShapedGlyph, Point)>,
        fonts: &FontDatabase,
        lines: TextLines,
    ) -> Result<Option<PlacedOutline>, RenderError> {
        let mut glyphs: Vec<_> = glyphs.collect();
        glyphs.sort_by_key(|(glyph, _)| glyph.cluster);
        for (glyph, pen) in glyphs {
            let outline = self.outline(glyph, pen, fonts, lines)?;
            if outline.is_some() {
                return Ok(outline);
            }
        }
        Ok(None)
    }

    /// The outline of `glyph` at `pen`, with the `lines` along it, or `None`
    /// when nothing is drawn for it.
    fn outline(
        &mut self,
        glyph: &ShapedGlyph,
        pen: Point,
        fonts: &FontDatabase,
        lines: TextLines,
    ) -> Result<Option<PlacedOutline>, RenderError> {
        let key = GlyphKey {
            font_id: glyph.font_id,
            glyph_id: glyph.glyph_id,
            size: glyph.font_size.to_bits(),
            turned: glyph.turned,
            synthetic: glyph.synthetic,
            lines,
        };
        let outline = match self.glyph_cache.get(&key) {
            Some(outline) => outline.clone(),
            None => {
                let outline = load_outline(glyph, fonts, lines)?;
                if self.glyph_cache.len() >= MAX_OUTLINES {
                    self.glyph_cache.clear();
                }
                self.glyph_cache.insert(key, outline.clone());
                outline
            }
        };
        Ok(outline.map(|(path, unit)| PlacedOutline {
            path,
            pen,
            unit: (unit, unit),
        }))
    }
}

/// The outline of `glyph` from its font, with the `lines` along it, and the
/// size of its [`PlacedOutline::unit`].
fn load_outline(
    glyph: &ShapedGlyph,
    fonts: &FontDatabase,
    lines: TextLines,
) -> Result<Option<(Path, f32)>, RenderError> {
    let face = LoadedFace::load(fonts, glyph.font_id)?;
    let font = face.ttf()?;
    let glyph_id = ttf_parser::GlyphId(glyph.glyph_id as u16);
    let scale = glyph.font_size / f32::from(font.units_per_em());
    let path = glyph_outline(&font, glyph_id, scale).and_then(|path| {
        let path = glyph.synthetic.apply(path, &font, glyph.font_size)?;
        if glyph.turned {
            path.transform(turn_transform(&font, glyph_id, scale))
        } else {
            Some(path)
        }
    });
    let advance = if glyph.turned {
        vertical_advance(&font, glyph_id)
    } else {
        font.glyph_hor_advance(glyph_id).map_or(0.0, f32::from)
    };
    let path = lines.add_to(path, &font, advance * scale, scale);
    let unit = 64.0 * f64::from(scale) / outline_steps(&font);
    Ok(path.map(|path| (path, unit as f32)))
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
