//! How wide and how high fonts say that glyphs are, in font units, as
//! `FreeType` reads it. A glyph made of others can have the measures of one of
//! them. In a named style the changes of measures have weights, like those of
//! the points of glyphs.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use harfrust::Font;
use read_fonts::tables::glyf::{CompositeGlyphFlags, Glyph};
use read_fonts::tables::loca::LocaGlyph;
use read_fonts::types::{F48Dot16, Fixed, GlyphId as ReadGlyphId};
use read_fonts::TableProvider;
use ttf_parser::{Face, GlyphId};

use super::shaping_fonts::StyledFont;
use super::style_place::StylePlace;

/// How many glyphs can be parts of each other.
const DEEPEST: usize = 32;

/// How much the changes that a font has for measures apply in a style.
#[derive(Default)]
pub(super) struct MeasureWeights {
    widths: Vec<Fixed>,
    heights: Vec<Fixed>,
}

impl MeasureWeights {
    /// The weights for `font` at `place`.
    pub(super) fn of(font: &Font, place: &StylePlace) -> Self {
        let tables = font.tables();
        let (widths, heights) = (tables.hvar().ok(), tables.vvar().ok());
        let widths = widths.and_then(|table| table.item_variation_store().ok());
        let heights = heights.and_then(|table| table.item_variation_store().ok());
        Self {
            widths: widths.map_or_else(Vec::new, |store| place.weights(&store)),
            heights: heights.map_or_else(Vec::new, |store| place.weights(&store)),
        }
    }
}

impl StyledFont {
    /// How wide `glyph` is in this font, which is parsed as `face`.
    pub(super) fn width(&self, face: &Face<'_>, glyph: GlyphId) -> i32 {
        let glyph = self.measured_part(glyph);
        let own = || face.tables().hmtx?.advance(glyph);
        let change = || {
            let table = self.rules.tables().hvar().ok()?;
            let places = self.rules.normalized_coords();
            table.advance_delta_with_scalars(glyph.0.into(), places, &self.weights.widths)
        };
        self.varied(own, change)
            .unwrap_or_else(|| face.glyph_hor_advance(glyph).map_or(0, i32::from))
    }

    /// How high `glyph` is in this font, which is parsed as `face`, or `None` if
    /// the font has nothing about that.
    pub(super) fn height(&self, face: &Face<'_>, glyph: GlyphId) -> Option<i32> {
        let glyph = self.measured_part(glyph);
        let own = || face.tables().vmtx?.advance(glyph);
        let change = || {
            let table = self.rules.tables().vvar().ok()?;
            let places = self.rules.normalized_coords();
            table.advance_delta_with_scalars(glyph.0.into(), places, &self.weights.heights)
        };
        self.varied(own, change)
            .or_else(|| face.glyph_ver_advance(glyph).map(i32::from))
    }

    /// The font's `own` measure after the `change` that a named style makes, in
    /// whole font units.
    fn varied(
        &self,
        own: impl FnOnce() -> Option<u16>,
        change: impl FnOnce() -> Option<F48Dot16>,
    ) -> Option<i32> {
        self.place.as_ref()?;
        let change = (change()?.to_bits() + 0x8000) >> 16;
        Some(i32::from(own()?) + change as i32)
    }

    /// The glyph whose measures `glyph` has: itself, or the last of its parts
    /// that says so.
    fn measured_part(&self, glyph: GlyphId) -> GlyphId {
        let tables = self.rules.tables();
        let (Ok(loca), Ok(glyf)) = (tables.loca(None), tables.glyf()) else {
            return glyph;
        };
        let part = |glyph: &GlyphId| {
            let id = ReadGlyphId::from(glyph.0);
            let Some(LocaGlyph::Glyph(Glyph::Composite(glyph))) = loca.get(id, &glyf) else {
                return None;
            };
            let has_measures = CompositeGlyphFlags::USE_MY_METRICS;
            let parts = glyph.components();
            let part = parts
                .filter(|part| part.flags.contains(has_measures))
                .last()?;
            u16::try_from(part.glyph.to_u32()).ok().map(GlyphId)
        };
        let parts = core::iter::successors(Some(glyph), part);
        parts.take(DEEPEST).last().unwrap_or(glyph)
    }
}

#[cfg(test)]
mod tests {
    use ttf_parser::GlyphId;

    use super::super::instances::parse_face;
    use super::super::shaping_fonts::StyledFont;
    use super::super::test_font::{build_with_boxes, fvar, make_composite, with_tables, Table};
    use super::super::test_variations::{hvar, vertical};

    /// The width and the height of both glyphs of `font` in a style at 0.3.
    fn measures(font: &[u8], tables: &[Table]) -> [(i32, Option<i32>); 2] {
        let fvar = fvar((*b"wght", [100, 400, 900]), &[(256, 550)]);
        let font = with_tables(font, &[&[(*b"fvar", fvar)], tables].concat());
        let index = 1 << 16;
        let styled = StyledFont::read(font.clone(), index).expect("font");
        let face = parse_face(&font, index).expect("face");
        [0, 1].map(|glyph| {
            let glyph = GlyphId(glyph);
            (styled.width(&face, glyph), styled.height(&face, glyph))
        })
    }

    fn boxes() -> Vec<u8> {
        build_with_boxes(2, &[], &[], None, &[[0, 0, 100, 500], [0, 0, 7, 7]])
    }

    /// 0.3 of 5 units is a bit more than a half.
    #[test]
    fn measures_change_by_whole_units() {
        assert_eq!(measures(&boxes(), &[]), [(100, None), (200, None)]);
        let widths = hvar([0.0, 1.0, 1.0], &[5, -100]);
        assert_eq!(measures(&boxes(), &[widths]), [(102, None), (170, None)]);
        let heights = vertical(&[900, 800], [0.0, 1.0, 1.0], &[5, -100]);
        assert_eq!(
            measures(&boxes(), &heights),
            [(100, Some(902)), (200, Some(770))]
        );
    }

    #[test]
    fn a_glyph_can_have_the_measures_of_a_part() {
        const HAS_MEASURES: i16 = 0x200;
        let widths = hvar([0.0, 1.0, 1.0], &[5, -100]);
        let mut font = boxes();
        make_composite(&mut font, 0);
        let own = measures(&font, core::slice::from_ref(&widths));
        assert_eq!(own.map(|(width, _)| width), [102, 170]);
        let mut font = boxes();
        make_composite(&mut font, HAS_MEASURES);
        assert_eq!(
            measures(&font, &[widths]).map(|(width, _)| width),
            [102, 102]
        );
    }
}
