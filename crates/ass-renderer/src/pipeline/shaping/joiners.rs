//! The joiners next to a piece of text that is shaped on its own.
//!
//! libass shapes each piece of one font, writing system and direction without
//! a word about what stands around it. Only a zero-width joiner or non-joiner
//! right next to the piece still has its say in how the letters there join.

use core::ops::Range;

/// The joiner right before the `piece` of `text` and the one right after it,
/// each empty when another character or nothing is there.
pub(super) fn joiners_around<'a>(text: &'a str, piece: &Range<usize>) -> [&'a str; 2] {
    let (before, after) = (&text[..piece.start], &text[piece.end..]);
    let first = after.chars().next().map_or(0, char::len_utf8);
    let last = before.chars().next_back().map_or(0, char::len_utf8);
    [&before[before.len() - last..], &after[..first]].map(|next| {
        if matches!(next, "\u{200C}" | "\u{200D}") {
            next
        } else {
            ""
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build_with_forms, Name};
    use super::super::{shape_text_with_style, ShapeStyle, ShapedGlyph};
    use super::joiners_around;
    use crate::pipeline::font_set::FontSet;

    #[test]
    fn only_joiners_count() {
        assert_eq!(
            joiners_around("a\u{200D}b\u{200C}c", &(4..5)),
            ["\u{200D}", "\u{200C}"]
        );
        assert_eq!(
            joiners_around("\u{200D}ab\u{200D}", &(4..5)),
            ["", "\u{200D}"]
        );
        assert_eq!(joiners_around("é\u{200B}x", &(5..6)), ["", ""]);
        assert_eq!(joiners_around("x", &(0..1)), ["", ""]);
    }

    /// The shapes that the letters of `text` take: `s` at the start of a word, `m`
    /// in its middle, `e` at its end, or `w` as a whole word.
    fn forms(text: &str, spaced: bool) -> String {
        let names: [Name<'_>; 2] = [(1, 0, 1, b"Joined"), (1, 0, 6, b"Joined")];
        let forms = [(*b"fina", 1, 2), (*b"init", 1, 3), (*b"medi", 1, 4)];
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(build_with_forms(&[(0x0628, 1)], &names, &forms));
        let fonts = FontSet::new(fonts);
        let style = ShapeStyle {
            spaced,
            ..ShapeStyle::default()
        };
        let shaped = shape_text_with_style(text, "Joined", 40.0, style, &fonts).expect("shape");
        let shapes = ["w", "e", "s", "m"];
        let form = |glyph: &ShapedGlyph| (glyph.cluster, shapes[glyph.glyph_id as usize - 1]);
        let mut letters: Vec<_> = shaped.glyphs.iter().map(form).collect();
        letters.sort_unstable();
        letters.into_iter().map(|(_, form)| form).collect()
    }

    #[test]
    fn letters_apart_join_across_a_joiner() {
        for (text, together, apart) in [
            ("بب", "se", "ww"),
            ("ب\u{200D}ب", "se", "se"),
            ("ب\u{200C}ب", "ww", "ww"),
            ("ب\u{200D}ب\u{200D}ب", "sme", "sme"),
            ("ب\u{200D}\u{200C}ب", "sw", "sw"),
            ("ب\u{200D}", "s", "s"),
            ("\u{200D}ب", "e", "e"),
            ("\u{200D}ب\u{200D}", "m", "m"),
        ] {
            assert_eq!(forms(text, false), together, "{text:?}");
            assert_eq!(forms(text, true), apart, "{text:?} with letter spacing");
        }
    }
}
