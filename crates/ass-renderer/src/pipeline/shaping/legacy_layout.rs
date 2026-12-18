//! Layout for character maps rustybuzz cannot read: one glyph per character
//! (or per Arabic ligature) with its advance width, as HarfBuzz lays out a
//! font without layout tables.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use rustybuzz::Direction;
use ttf_parser::{Face, GlyphId};

use super::arabic_joining::{arabic_units, Unit};
use super::charmap::Charmap;

/// A glyph id, its cluster, and its x/y offset and x/y advance in font units.
pub(super) type GlyphUnits = (u32, u32, [i32; 4]);

/// The glyphs of `text` in `face`, whose map is `charmap`: each character
/// is converted to the map's encoding, as libass does before its glyph
/// lookup, and letters of legacy Arabic fonts are joined first. Missing
/// characters get glyph 0; marks take no room. Right-to-left runs come out
/// in display order.
pub(super) fn legacy_units(
    face: &Face<'_>,
    charmap: Charmap<'_>,
    text: &str,
    direction: Option<Direction>,
) -> Vec<GlyphUnits> {
    let units: Vec<Unit> = if charmap.is_arabic() {
        arabic_units(text, |ch| {
            charmap.glyph(face, ch).is_some_and(|glyph| glyph.0 != 0)
        })
    } else {
        text.char_indices()
            .map(|(offset, ch)| (ch, offset, false))
            .collect()
    };
    let mut glyphs: Vec<GlyphUnits> = units
        .into_iter()
        .map(|(ch, offset, mark)| {
            let glyph = charmap.glyph(face, ch).unwrap_or(GlyphId(0));
            let advance = if mark {
                0
            } else {
                face.glyph_hor_advance(glyph).map_or(0, i32::from)
            };
            let cluster = u32::try_from(offset).unwrap_or(u32::MAX);
            (u32::from(glyph.0), cluster, [0, 0, advance, 0])
        })
        .collect();
    if direction == Some(Direction::RightToLeft) {
        glyphs.reverse();
    }
    glyphs
}

#[cfg(test)]
mod tests {
    use super::super::charmap::Charmap;
    use super::super::test_font::build_with_charset;
    use super::legacy_units;
    use rustybuzz::Direction;
    use ttf_parser::Face;

    /// A Simplified Arabic font with beh (initial form missing on purpose
    /// for `missing_initial`), jeem's final form, fatha and `A`.
    fn arabic(
        text: &str,
        direction: Option<Direction>,
        missing_initial: bool,
    ) -> Vec<(u32, u32, i32)> {
        let initial = if missing_initial { 0xF000 } else { 0xF149 };
        let map = [
            (initial, 1),
            (0xF14A, 2),
            (0xF150, 3),
            (0xF1C4, 4),
            (0x41, 5),
        ];
        let font = build_with_charset(6, &[(3, 0, &map)], &[], Some(178));
        let face = Face::parse(&font, 0).expect("font");
        legacy_units(&face, Charmap::of(&face), text, direction)
            .into_iter()
            .map(|(glyph, cluster, [_, _, advance, _])| (glyph, cluster, advance))
            .collect()
    }

    #[test]
    fn arabic_letters_are_joined_and_mapped_through_the_charset() {
        assert_eq!(
            arabic("بَج", None, false),
            [(1, 0, 200), (4, 2, 0), (3, 4, 400)]
        );
        assert_eq!(
            arabic("بَج", Some(Direction::RightToLeft), false),
            [(3, 4, 400), (4, 2, 0), (1, 0, 200)]
        );
    }

    #[test]
    fn arabic_fonts_fall_back_to_the_plain_letter_or_glyph_zero() {
        assert_eq!(arabic("بج", None, true), [(2, 0, 300), (3, 2, 400)]);
        assert_eq!(arabic("Aد", None, false), [(5, 0, 600), (0, 1, 100)]);
    }
}
