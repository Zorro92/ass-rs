//! Layout for character maps rustybuzz cannot read: one glyph per character
//! (or per Arabic ligature) with its advance width, as HarfBuzz lays out a
//! font without layout tables.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use rustybuzz::Direction;
use ttf_parser::{Face, GlyphId};

use super::arabic_joining::{arabic_units, Unit};
use super::charmap::Charmap;
use super::mark_position::position_marks;

/// Paired brackets, whose mirror images right-to-left runs draw, as
/// HarfBuzz does when the font has them.
const MIRRORED: [(char, char); 6] = [
    ('(', ')'),
    ('<', '>'),
    ('[', ']'),
    ('{', '}'),
    ('\u{AB}', '\u{BB}'),
    ('\u{2039}', '\u{203A}'),
];

/// A glyph id, its cluster, and its x/y offset and x/y advance in font units.
pub(super) type GlyphUnits = (u32, u32, [i32; 4]);

/// The glyphs of `text` in `face`, whose map is `charmap`: each character
/// is converted to the map's encoding, as libass does before its glyph
/// lookup, and letters of legacy Arabic fonts are joined first. Missing
/// characters get glyph 0. Marks take no room and are placed on their
/// letter. Right-to-left runs mirror brackets and come out in display order.
pub(super) fn legacy_units(
    face: &Face<'_>,
    charmap: Charmap<'_>,
    text: &str,
    direction: Direction,
) -> Vec<GlyphUnits> {
    let has = |ch: char| charmap.glyph(face, ch).is_some_and(|glyph| glyph.0 != 0);
    let mut units: Vec<Unit> = if charmap.is_arabic() {
        arabic_units(text, has)
    } else {
        text.char_indices()
            .map(|(offset, ch)| Unit::plain(ch, offset))
            .collect()
    };
    let forward = direction != Direction::RightToLeft;
    if !forward {
        for unit in &mut units {
            if let Some(mirror) = mirrored(unit.ch).filter(|&mirror| has(mirror)) {
                unit.ch = mirror;
            }
        }
    }
    let mut glyphs: Vec<GlyphUnits> = units
        .iter()
        .map(|unit| {
            let glyph = charmap.glyph(face, unit.ch).unwrap_or(GlyphId(0));
            let advance = if unit.mark.is_some() {
                0
            } else {
                face.glyph_hor_advance(glyph).map_or(0, i32::from)
            };
            let cluster = u32::try_from(unit.offset).unwrap_or(u32::MAX);
            (u32::from(glyph.0), cluster, [0, 0, advance, 0])
        })
        .collect();
    position_marks(face, &units, &mut glyphs, forward);
    if !forward {
        glyphs.reverse();
    }
    glyphs
}

/// The mirror image of `ch`, which right-to-left runs draw in its place.
fn mirrored(ch: char) -> Option<char> {
    MIRRORED.iter().find_map(|&(left, right)| match ch {
        _ if ch == left => Some(right),
        _ if ch == right => Some(left),
        _ => None,
    })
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
    fn arabic(text: &str, direction: Direction, missing_initial: bool) -> Vec<(u32, u32, i32)> {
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
            arabic("بَج", Direction::LeftToRight, false),
            [(1, 0, 200), (4, 2, 0), (3, 4, 400)]
        );
        assert_eq!(
            arabic("بَج", Direction::RightToLeft, false),
            [(3, 4, 400), (4, 2, 0), (1, 0, 200)]
        );
    }

    #[test]
    fn arabic_fonts_fall_back_to_the_plain_letter_or_glyph_zero() {
        assert_eq!(
            arabic("بج", Direction::LeftToRight, true),
            [(2, 0, 300), (3, 2, 400)]
        );
        assert_eq!(
            arabic("Aد", Direction::LeftToRight, false),
            [(5, 0, 600), (0, 1, 100)]
        );
    }

    #[test]
    fn right_to_left_runs_mirror_brackets_the_font_has() {
        let map = [(0x28, 1), (0x29, 2), (0x5B, 3)];
        let font = build_with_charset(4, &[(3, 2, &map)], &[], None);
        let face = Face::parse(&font, 0).expect("font");
        let glyphs = |direction| -> Vec<u32> {
            legacy_units(&face, Charmap::of(&face), "([«)", direction)
                .into_iter()
                .map(|(glyph, ..)| glyph)
                .collect()
        };
        assert_eq!(glyphs(Direction::LeftToRight), [1, 3, 0, 2]);
        assert_eq!(glyphs(Direction::RightToLeft), [1, 0, 3, 2]);
    }
}
