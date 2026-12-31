//! How wide and how high fonts say that glyphs are, in font units, as
//! `FreeType` reads it. A glyph made of others can have the measures of one of
//! them. In a named style the changes of measures have weights, like those of
//! the points of glyphs.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use harfrust::Font;
use read_fonts::tables::glyf::{CompositeGlyphFlags, Glyph};
use read_fonts::tables::loca::LocaGlyph;
use read_fonts::types::{Fixed, GlyphId, Point};
use read_fonts::TableProvider;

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
    /// How wide `glyph` is.
    pub(super) fn width(&self, glyph: GlyphId) -> i32 {
        let glyph = self.measured_part(glyph);
        let tables = self.rules.tables();
        let own = tables.hmtx().ok().and_then(|table| {
            let is_listed = self.has(glyph, table.h_metrics().len());
            table.advance(glyph).filter(|_| is_listed)
        });
        let change = || {
            let Ok(table) = tables.hvar() else {
                return self.end_change(glyph, |[_, right, ..]| right.x);
            };
            let places = self.rules.normalized_coords();
            let change = table.advance_delta_with_scalars(glyph, places, &self.weights.widths);
            change.map(|change| change.to_bits())
        };
        own.map_or(0, |own| self.changed(own, change))
    }

    /// How high `glyph` is, or `None` if the font has nothing about that.
    pub(super) fn height(&self, glyph: GlyphId) -> Option<i32> {
        let glyph = self.measured_part(glyph);
        let tables = self.rules.tables();
        let table = tables.vmtx().ok()?;
        let is_listed = self.has(glyph, table.v_metrics().len());
        let own = table.advance(glyph).filter(|_| is_listed)?;
        let change = || {
            let Ok(table) = tables.vvar() else {
                return self.end_change(glyph, |[.., bottom]| bottom.y);
            };
            let places = self.rules.normalized_coords();
            let change = table.advance_delta_with_scalars(glyph, places, &self.weights.heights);
            change.map(|change| change.to_bits())
        };
        Some(self.changed(own, change))
    }

    /// Whether the font has `glyph`, or one of its `count` measures is that of it.
    fn has(&self, glyph: GlyphId, count: usize) -> bool {
        let glyph = glyph.to_u32();
        glyph < self.rules.num_glyphs() || (glyph as usize) < count
    }

    /// The font's `own` measure after the `change` that a named style makes, in
    /// whole font units. The change is in 65536ths of one.
    fn changed(&self, own: u16, change: impl FnOnce() -> Option<i64>) -> i32 {
        let is_named = self.place.is_some()
            || (self.rules.normalized_coords().iter()).any(|place| place.to_bits() != 0);
        let change = is_named.then(change).flatten().unwrap_or(0);
        i32::from(own) + ((change + 0x8000) >> 16) as i32
    }

    /// How far a named style moves one of the four points that say where `glyph`
    /// ends: to the left, right, top and bottom. That is for fonts that have no
    /// table with the changes of measures.
    fn end_change(&self, glyph: GlyphId, end: fn([Point<Fixed>; 4]) -> Fixed) -> Option<i64> {
        let tables = self.rules.tables();
        let (glyf, loca) = (tables.glyf().ok()?, tables.loca(None).ok()?);
        let places = self.rules.normalized_coords();
        let table = tables.gvar().ok()?;
        let ends = table.phantom_point_deltas(&glyf, &loca, places, glyph)?;
        Some(end(ends).to_bits().into())
    }

    /// The glyph whose measures `glyph` has: itself, or the last of its parts
    /// that says so.
    fn measured_part(&self, glyph: GlyphId) -> GlyphId {
        let tables = self.rules.tables();
        let (Ok(loca), Ok(glyf)) = (tables.loca(None), tables.glyf()) else {
            return glyph;
        };
        let part = |glyph: &GlyphId| {
            let Some(LocaGlyph::Glyph(Glyph::Composite(glyph))) = loca.get(*glyph, &glyf) else {
                return None;
            };
            let has_measures = CompositeGlyphFlags::USE_MY_METRICS;
            let parts = glyph.components();
            let part = parts
                .filter(|part| part.flags.contains(has_measures))
                .last()?;
            Some(part.glyph)
        };
        let parts = core::iter::successors(Some(glyph), part);
        parts.take(DEEPEST).last().unwrap_or(glyph)
    }
}

#[cfg(test)]
mod tests {
    use read_fonts::types::GlyphId;

    use super::super::shaping_fonts::StyledFont;
    use super::super::test_font::{build_with_boxes, fvar, make_composite, with_tables, Table};
    use super::super::test_variations::{gvar, hvar, vertical, Move};

    /// The width and the height of both glyphs of `font` in a style at 0.3.
    fn measures(font: &[u8], tables: &[Table]) -> [(i32, Option<i32>); 2] {
        let fvar = fvar((*b"wght", [100, 400, 900]), &[(256, 550)]);
        let font = with_tables(font, &[&[(*b"fvar", fvar)], tables].concat());
        let styled = StyledFont::read(font, 1 << 16).expect("font");
        [0, 1].map(|glyph| {
            let glyph = GlyphId::new(glyph);
            (styled.width(glyph), styled.height(glyph))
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

    /// The first glyph has four points. The sixth one is where it ends to the right
    /// and the eighth where it ends below. What the outlines say about these counts
    /// only without the other tables.
    #[test]
    fn outlines_say_how_measures_change_if_nothing_else_does() {
        let moves: [&[Move]; 2] = [
            &[
                ([0.0, 1.0, 1.0], 6, (-100, 0)),
                ([0.0, 1.0, 1.0], 5, (100, 0)),
                ([0.0, 1.0, 1.0], 8, (0, -50)),
            ],
            &[],
        ];
        let heights = vertical(&[900, 800], [0.0, 1.0, 1.0], &[5, -100]);
        let is_height = |table: &Table| &table.0 != b"VVAR";
        let own: Vec<Table> = heights.iter().filter(|t| is_height(t)).cloned().collect();
        let tables = [&own[..], &[gvar(&moves)]].concat();
        let of_outline = [(70, Some(885)), (200, Some(800))];
        assert_eq!(measures(&boxes(), &tables), of_outline);
        let widths = hvar([0.0, 1.0, 1.0], &[5, -100]);
        let tables = [&heights[..], &[gvar(&moves), widths]].concat();
        let of_tables = [(102, Some(902)), (170, Some(770))];
        assert_eq!(measures(&boxes(), &tables), of_tables);
    }

    #[test]
    fn what_is_no_glyph_of_the_font_has_no_measures() {
        let heights = vertical(&[900, 800], [0.0, 1.0, 1.0], &[]);
        let font = StyledFont::read(with_tables(&boxes(), &heights), 0).expect("font");
        let measures = |glyph| (font.width(glyph), font.height(glyph));
        assert_eq!(measures(GlyphId::new(1)), (200, Some(800)));
        assert_eq!(measures(GlyphId::new(2)), (0, None));
    }
}
