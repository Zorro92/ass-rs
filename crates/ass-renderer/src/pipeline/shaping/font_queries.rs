//! What HarfBuzz asks about the glyphs of a font while it shapes text. As in
//! libass, the answers are not the font's own numbers but what `FreeType` makes
//! of its glyphs at the shaping size, in 64ths of a pixel.

use harfrust::{FontFuncs, GlyphExtents, GlyphId, NominalGlyphs, ShaperFont};

use super::charmap::Charmap;
use super::sized_face::SizedFace;
use super::turned_glyphs::Turns;
use super::vertical::turns;

/// The answers for the text of a run in one face.
pub(super) struct FontQueries<'a> {
    face: &'a SizedFace<'a>,
    charmap: Charmap<'a>,
    /// Which glyphs of an `@` font are turned: those that are first asked for a
    /// character that is. A glyph that a rule of the font brings in isn't, such as
    /// that of a letter which HarfBuzz takes apart before.
    turns: Option<&'a Turns>,
}

impl<'a> FontQueries<'a> {
    /// Answers for `face`, whose glyphs `turns` tells about if it is one of an `@`
    /// font.
    pub(super) fn new(face: &'a SizedFace<'a>, turns: Option<&'a Turns>) -> Self {
        Self {
            face,
            charmap: Charmap::of(&face.ttf),
            turns,
        }
    }

    /// `glyph`, which the font has for `ch`.
    fn found(&self, ch: char, glyph: Option<ttf_parser::GlyphId>) -> Option<GlyphId> {
        let glyph = GlyphId::from(glyph.filter(|glyph| glyph.0 != 0)?.0);
        self.is_turned(glyph, turns(ch));
        Some(glyph)
    }

    /// Whether `glyph` is turned, which `now` says if it wasn't asked for before.
    fn is_turned(&self, glyph: GlyphId, now: bool) -> bool {
        let glyph = (self.face.id, self.face.size.is_of_font(), glyph);
        self.turns.is_some_and(|turns| turns.settle(glyph, now))
    }
}

impl FontFuncs for FontQueries<'_> {
    fn nominal_glyph(&self, _: &ShaperFont<'_, '_>, ch: u32) -> Option<GlyphId> {
        let ch = char::from_u32(ch)?;
        let glyph = self.charmap.glyph(&self.face.ttf, ch);
        if is_taken_apart(ch) {
            return glyph.map(|glyph| glyph.0.into());
        }
        self.found(ch, glyph)
    }

    /// Only text whose letters are not taken apart is asked about like this.
    fn nominal_glyphs(&self, _: &ShaperFont<'_, '_>, glyphs: NominalGlyphs<'_>) -> usize {
        let find = |ch| {
            let ch = char::from_u32(ch)?;
            self.found(ch, self.charmap.glyph(&self.face.ttf, ch))
        };
        let mut found = 0;
        for (ch, glyph) in glyphs {
            let Some(own) = find(ch) else {
                break;
            };
            *glyph = own;
            found += 1;
        }
        found
    }

    fn variation_glyph(&self, _: &ShaperFont<'_, '_>, ch: u32, selector: u32) -> Option<GlyphId> {
        let (ch, selector) = (char::from_u32(ch)?, char::from_u32(selector)?);
        self.found(ch, self.charmap.variation(&self.face.ttf, ch, selector))
    }

    fn glyph_h_advance(&self, _: &ShaperFont<'_, '_>, glyph: GlyphId) -> i32 {
        let turned = self.is_turned(glyph, false);
        let advance = own_id(glyph).map_or(0, |glyph| self.face.advance(glyph, turned));
        whole_number(advance)
    }

    fn glyph_extents(&self, _: &ShaperFont<'_, '_>, glyph: GlyphId) -> Option<GlyphExtents> {
        let covered = self.face.covered(own_id(glyph)?);
        let [left, bottom, right, top] = covered.map(whole_number);
        Some(GlyphExtents {
            x_bearing: left,
            y_bearing: top,
            width: right.saturating_sub(left),
            height: bottom.saturating_sub(top),
        })
    }
}

/// Whether HarfBuzz replaces the letter `ch` by the two that it is made of before
/// it asks for glyphs, and never puts it together again: a letter of India or
/// Tibet that Unicode excludes from composition. It leaves two of Bengali whole.
fn is_taken_apart(ch: char) -> bool {
    matches!(
        u32::from(ch),
        0x0958..=0x095F
            | 0x0A33
            | 0x0A36
            | 0x0A59..=0x0A5B
            | 0x0A5E
            | 0x0B5C..=0x0B5D
            | 0x0F43
            | 0x0F4D
            | 0x0F52
            | 0x0F57
            | 0x0F5C
            | 0x0F69
            | 0x0F76
            | 0x0F78
            | 0x0F93
            | 0x0F9D
            | 0x0FA2
            | 0x0FA7
            | 0x0FAC
            | 0x0FB9
    )
}

/// The id of `glyph` in the font.
pub(super) fn own_id(glyph: GlyphId) -> Option<ttf_parser::GlyphId> {
    let id = u16::try_from(glyph.to_u32()).ok()?;
    Some(ttf_parser::GlyphId(id))
}

/// `length` as HarfBuzz takes it.
fn whole_number(length: i64) -> i32 {
    i32::try_from(length).unwrap_or(if length < 0 { i32::MIN } else { i32::MAX })
}

#[cfg(test)]
mod tests {
    use super::super::shape_text;
    use super::super::test_font::{build_with_boxes, build_with_charset, build_with_forms, Name};
    use crate::pipeline::font_set::FontSet;

    const NAMES: &[Name<'_>] = &[(1, 0, 1, b"Font"), (1, 0, 6, b"Font")];

    /// The glyphs of `text` in display order at the shaping size, with the pixels
    /// that each is moved by.
    fn shaped(font: Vec<u8>, text: &str) -> Vec<(u32, [f32; 2])> {
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(font);
        let shaped = shape_text(text, "Font", 256.0, &FontSet::new(fonts)).expect("shape");
        let glyphs = shaped.glyphs.iter();
        glyphs
            .map(|glyph| (glyph.glyph_id, [glyph.x_offset, glyph.y_offset]))
            .collect()
    }

    fn ids(font: &[u8], text: &str) -> Vec<u32> {
        let glyphs = shaped(font.to_vec(), text);
        glyphs.iter().map(|(id, _)| *id).collect()
    }

    /// A font with a glyph for each of `characters`, counted from 1.
    fn unicode(characters: &[u16]) -> Vec<u8> {
        let map: Vec<_> = characters.iter().copied().zip(1..).collect();
        build_with_charset(map.len() as u16 + 1, &[(3, 1, &map)], NAMES, None)
    }

    /// Where the glyphs of an x with two acutes go in a font without rules for
    /// marks. The letter is 200 units wide, which are 51 pixels, and has these
    /// `boxes`, like the mark.
    fn with_two_marks(boxes: [[i16; 4]; 2]) -> Vec<(u32, [f32; 2])> {
        let map = [(0x78, 1), (0x301, 2)];
        let boxes = [[0; 4], boxes[0], boxes[1]];
        let font = build_with_boxes(3, &[(3, 1, &map)], NAMES, None, &boxes);
        shaped(font, "x\u{301}\u{301}")
    }

    /// What [`with_two_marks`] gives when the letter is `top` pixels high and the
    /// mark is in `width` pixels, from `low` to `high`. The gap below each mark is
    /// 62 units, a 16th of the em.
    fn stacked(top: f32, width: f32, [low, high]: [f32; 2]) -> [(u32, [f32; 2]); 3] {
        let across = (51.0 - width) / 2.0 - 51.0;
        let gap = 15.875;
        let first = top + gap - low;
        let second = first + high - low + gap;
        [
            (1, [0.0, 0.0]),
            (2, [across, -first]),
            (2, [across, -second]),
        ]
    }

    /// 125 units of this font are 32 pixels.
    #[test]
    fn marks_go_over_letters() {
        let glyphs = with_two_marks([[0, 0, 125, 500], [0, 125, 125, 250]]);
        assert_eq!(glyphs, stacked(128.0, 32.0, [32.0, 64.0]));
    }

    /// FreeType hints the letter to 102.4 pixels, and the mark to go from 26 up
    /// instead of 25.6.
    #[cfg(feature = "hinting")]
    #[test]
    fn marks_go_by_the_whole_pixels_of_hinted_glyphs() {
        let glyphs = with_two_marks([[0, 0, 200, 400], [0, 100, 100, 150]]);
        assert_eq!(glyphs, stacked(103.0, 26.0, [26.0, 39.0]));
    }

    #[test]
    fn letters_take_the_forms_that_the_font_has() {
        let font = unicode(&[0x628, 0xFE8F, 0xFE90, 0xFE91, 0xFE92, 0x62F, 0xFEAA]);
        assert_eq!(ids(&font, "ب"), [2]);
        assert_eq!(ids(&font, "ببب"), [3, 5, 4]);
        assert_eq!(ids(&font, "بد"), [7, 4]);
        assert_eq!(ids(&font, "دب"), [2, 6]);
    }

    /// The glyph and the width of `letter` in a font for `script`, and in the same
    /// one for vertical text. The font has a glyph for it, 3, and a rule that
    /// brings that in for the first of its two `parts`.
    fn upright_and_turned(script: [u8; 4], letter: u16, parts: [u16; 2]) -> [(u32, f32); 2] {
        let map = [(parts[0], 1), (parts[1], 2), (letter, 3)];
        let forms = [(*b"nukt", 1, 3), (*b"xxxx", 1, 2)];
        let mut font = build_with_forms(&map, NAMES, &forms);
        let place = font.windows(4).position(|bytes| bytes == b"DFLT");
        let place = place.expect("a script");
        font[place..place + 4].copy_from_slice(&script);
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(font);
        let fonts = FontSet::new(fonts);
        let text = String::from_utf16(&[letter]).expect("a letter");
        ["Font", "@Font"].map(|family| {
            let shaped = shape_text(&text, family, 256.0, &fonts).expect("shape");
            let glyph = &shaped.glyphs[0];
            (glyph.glyph_id, glyph.x_advance)
        })
    }

    /// The font has a glyph for the Devanagari letter za, but the one that is drawn
    /// is that of a rule for ja, one of the two that za is made of. In a font for
    /// vertical text it is then as wide as it is upright.
    #[test]
    fn letters_that_are_taken_apart_have_other_glyphs() {
        let [upright, turned] = upright_and_turned(*b"dev2", 0x95B, [0x91C, 0x93C]);
        assert_eq!(upright.0, 3);
        assert_eq!(turned, upright);
    }

    /// HarfBuzz leaves the Bengali letters rra and rha whole.
    #[test]
    fn letters_that_are_left_whole_are_turned() {
        for (letter, first) in [(0x9DC, 0x9A1), (0x9DD, 0x9A2)] {
            let [upright, turned] = upright_and_turned(*b"bng2", letter, [first, 0x9BC]);
            assert_eq!([upright.0, turned.0], [3, 3]);
            assert!(turned.1 > upright.1, "{turned:?} {upright:?}");
        }
    }

    #[test]
    fn letters_and_marks_form_ligatures() {
        let font = unicode(&[
            0x644, 0x627, 0xFEDF, 0xFEE0, 0xFE8E, 0xFEFB, 0xFEFC, 0x645, 0xFEE4, 0x62D, 0xFEA4,
            0xFD88, 0xFCCC, 0x64E, 0x651, 0xFC60,
        ]);
        assert_eq!(ids(&font, "لا"), [6]);
        assert_eq!(ids(&font, "للا"), [7, 3]);
        assert_eq!(ids(&font, "لمحل"), [1, 12]);
        assert_eq!(ids(&font, "لمم"), [8, 13]);
        assert_eq!(ids(&font, "لَّ"), [16, 1]);
        assert_eq!(ids(&font, "لَاّ"), [15, 14, 6]);
    }

    /// Lam at the start of a word and inside it share a glyph in the fonts for
    /// Simplified Arabic. HarfBuzz then finds the ligatures of one of the two
    /// for both.
    #[test]
    fn letters_that_share_a_glyph_share_the_rules_that_are_found() {
        let forms = [(0xF17C, 1), (0xF17B, 2), (0xF141, 3), (0xF142, 4)];
        let ligatures = [(0xF1BD, 5), (0xF1BC, 6)];
        let map = [&forms[..], &ligatures].concat();
        let font = build_with_charset(7, &[(3, 0, &map)], NAMES, Some(178));
        assert_eq!(ids(&font, "لا"), [5]);
        assert_eq!(ids(&font, "للا"), [5, 2]);
    }

    #[test]
    fn a_font_with_its_own_rules_keeps_them() {
        let map = [(0x628, 1), (0xFE8F, 2), (0xFE91, 2)];
        let font = build_with_forms(&map, NAMES, &[(*b"init", 1, 3), (*b"fina", 1, 3)]);
        assert_eq!(ids(&font, "ب"), [1]);
        let font = build_with_forms(&map, NAMES, &[(*b"smcp", 1, 3)]);
        assert_eq!(ids(&font, "ب"), [2]);
    }

    #[test]
    fn legacy_maps_are_read_through_the_charset() {
        let map = [
            (0xF14A, 1),
            (0xF149, 2),
            (0xF151, 3),
            (0xF150, 4),
            (0xF1C4, 5),
            (0x41, 6),
        ];
        let font = build_with_charset(7, &[(3, 0, &map)], NAMES, Some(178));
        assert_eq!(ids(&font, "بَج"), [4, 5, 2]);
        assert_eq!(ids(&font, "د"), [0]);
        let font = build_with_charset(7, &[(3, 0, &map[2..])], NAMES, Some(178));
        assert_eq!(ids(&font, "بج"), [4, 0]);
    }

    #[test]
    fn right_to_left_text_mirrors_brackets_the_font_has() {
        let map = [(0x28, 1), (0x29, 2), (0x5B, 3), (0x5D0, 4)];
        let font = build_with_charset(5, &[(3, 1, &map)], NAMES, None);
        assert_eq!(ids(&font, "א(א)א"), [4, 1, 4, 2, 4]);
        assert_eq!(ids(&font, "א[א"), [4, 3, 4]);
    }
}
