//! How far the glyphs of a letter are drawn from where the pen is, in the
//! steps that HarfBuzz takes: it rounds the way from a letter to a mark on it,
//! and that from the mark to one on top of it.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use ttf_parser::gpos::PositioningSubtable;
use ttf_parser::opentype_layout::LayoutTable;
use ttf_parser::GlyphId;

use super::hinted_advance::HintedAdvances;

/// A glyph of a letter, which its font moves by `offset` and gives an `advance`,
/// in font units.
#[derive(Clone, Copy)]
pub(super) struct LetterGlyph {
    pub(super) id: GlyphId,
    pub(super) offset: (i32, i32),
    pub(super) advance: i32,
    /// The advance in 64ths of a pixel at the shaping size.
    pub(super) hinted: i64,
}

/// A mark that has its place, counted from the start of the letter.
struct PlacedMark {
    id: GlyphId,
    units: (i32, i32),
    at: (i64, i64),
}

/// The offsets of the glyphs of a `letter` in 64ths of a pixel at the shaping
/// size. The glyphs come in the order they are drawn in, the marks before
/// their letter if `marks_first`. `rules` is the `GPOS` table of their font.
pub(super) fn letter_offsets(
    letter: &[LetterGlyph],
    marks_first: bool,
    rules: Option<LayoutTable<'_>>,
    scale: HintedAdvances,
) -> Vec<(i64, i64)> {
    let mut start = (0, 0);
    let mut offsets = Vec::with_capacity(letter.len());
    let mut pens = Vec::with_capacity(letter.len());
    for glyph in letter {
        offsets.push((scale.placed(glyph.offset.0), scale.placed(glyph.offset.1)));
        pens.push(start);
        start = (start.0 + glyph.advance, start.1 + glyph.hinted);
    }
    let mut marks: Vec<PlacedMark> = Vec::new();
    for at in 0..letter.len() {
        let at = if marks_first {
            letter.len() - 1 - at
        } else {
            at
        };
        let (glyph, pen) = (letter[at], pens[at]);
        if glyph.advance != 0 {
            continue;
        }
        let units = (glyph.offset.0 + pen.0, glyph.offset.1);
        let way = |from: (i32, i32)| (units.0 - from.0, units.1 - from.1);
        let on_mark = marks.iter().rev().find(|mark| {
            rules.is_some_and(|rules| hangs_on(rules, glyph.id, mark.id, way(mark.units)))
        });
        let (from, base) = on_mark.map_or(((0, 0), (0, 0)), |mark| (mark.units, mark.at));
        let (x, y) = way(from);
        let place = (base.0 + scale.attached(x), base.1 + scale.attached(y));
        offsets[at] = (place.0 - pen.1, place.1);
        marks.push(PlacedMark {
            id: glyph.id,
            units,
            at: place,
        });
    }
    offsets
}

/// Whether the `rules` of a font put `mark` on `other`, another mark, by moving
/// it `way` from there.
fn hangs_on(rules: LayoutTable<'_>, mark: GlyphId, other: GlyphId, way: (i32, i32)) -> bool {
    let mut tables = rules
        .lookups
        .into_iter()
        .flat_map(|lookup| lookup.subtables.into_iter::<PositioningSubtable<'_>>());
    tables.any(|table| {
        let PositioningSubtable::MarkToMark(table) = table else {
            return false;
        };
        let anchors = || {
            let (class, own) = table.marks.get(table.mark1_coverage.get(mark)?)?;
            let row = table.mark2_coverage.get(other)?;
            Some((own, table.mark2_matrix.get(row, class)?))
        };
        anchors().is_some_and(|(own, others)| {
            let distance = |to: i16, from: i16| i32::from(to) - i32::from(from);
            (distance(others.x, own.x), distance(others.y, own.y)) == way
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::test_font::build_with_stacked_marks;
    use super::super::FontMetrics;
    use super::{letter_offsets, GlyphId, HintedAdvances, LetterGlyph};
    use ttf_parser::Face;

    const LETTER: u16 = 1;
    const DOT: u16 = 2;
    const VOWEL: u16 = 3;

    /// The offsets of glyphs, each with an offset and an advance in font units.
    /// The vowel goes 10 units left of the dot and 20 above it. An em is 16 384
    /// 64ths of a pixel high.
    fn offsets(glyphs: &[(u16, (i32, i32), i32)], marks_first: bool) -> Vec<(i64, i64)> {
        let font = build_with_stacked_marks((VOWEL, [5, 0]), (DOT, [-5, 20]));
        let face = Face::parse(&font, 0).expect("font");
        let scale = HintedAdvances::of(&face, &FontMetrics::from_face(&face), 20.0.into());
        let glyphs: Vec<_> = glyphs
            .iter()
            .map(|&(id, offset, advance)| LetterGlyph {
                id: GlyphId(id),
                offset,
                advance,
                hinted: scale.hinted(None, advance, advance),
            })
            .collect();
        letter_offsets(&glyphs, marks_first, face.tables().gpos, scale)
    }

    /// 90 units are 1474.56 steps, and 10 are 163.84.
    #[test]
    fn a_mark_on_a_mark_is_rounded_from_there() {
        let (dot, vowel) = ((DOT, (90, 0), 0), (VOWEL, (80, 20), 0));
        let letter = (LETTER, (0, 0), 500);
        let expected = [(1475 - 164, 328), (1475, 0), (0, 0)];
        assert_eq!(offsets(&[vowel, dot, letter], true), expected);
        let after = |(id, (x, y), advance)| (id, (x - 500, y), advance);
        let expected = [(0, 0), (1475 - 8192, 0), (1311 - 8192, 328)];
        assert_eq!(
            offsets(&[letter, after(dot), after(vowel)], false),
            expected
        );
    }

    #[test]
    fn a_mark_elsewhere_is_rounded_from_the_letter() {
        let (dot, letter) = ((DOT, (90, 0), 0), (LETTER, (0, 0), 500));
        let vowel = (VOWEL, (81, 20), 0);
        let expected = [(1327, 328), (1475, 0), (0, 0)];
        assert_eq!(offsets(&[vowel, dot, letter], true), expected);
    }

    #[test]
    fn letters_are_moved_by_themselves() {
        let glyphs = [(LETTER, (3, -3), 500), (LETTER, (0, 7), 499)];
        assert_eq!(offsets(&glyphs, false), [(49, -49), (0, 115)]);
    }
}
