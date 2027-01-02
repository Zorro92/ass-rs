//! The glyphs of characters that shaping made a part of another letter, like
//! the end of a ligature. libass doesn't draw them, but measures text with them.

use super::charmap::Charmap;
use super::face_runs::is_ignorable;
use super::faces::LoadedFace;
use super::sized_face::SizedFace;
use super::{ShapeStyle, ShapedGlyph};
use crate::pipeline::font_set::FontSet;
use crate::utils::RenderError;

impl ShapedGlyph {
    /// The glyph that the character `ch` has by itself if this is the glyph of
    /// the letter it became a part of. An invisible character has the one for
    /// missing glyphs: libass looks for no other.
    pub(crate) fn of_part(
        &self,
        ch: char,
        style: ShapeStyle,
        fonts: &FontSet,
    ) -> Result<Self, RenderError> {
        let loaded = LoadedFace::load(fonts, self.font_id)?;
        let face = SizedFace::new(fonts, &loaded, self.size.is_of_font(), style)?;
        let own = Charmap::of(&face.font.rules.tables()).glyph(ch);
        let id = own.filter(|_| !is_ignorable(ch)).unwrap_or_default();
        Ok(face.measured(id, self))
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build_with_boxes, Name};
    use super::ShapeStyle;
    use crate::pipeline::font_set::FontSet;
    use crate::pipeline::shaping::shape_text;

    #[test]
    fn a_part_of_a_letter_has_its_own_glyph_advance_and_ink() {
        let map = [(0x41, 1), (0x42, 2)];
        let boxes = [[0; 4], [0, 0, 100, 400], [50, 0, 150, 700]];
        let names: [Name<'_>; 2] = [(1, 0, 1, b"Parts"), (1, 0, 6, b"Parts")];
        let mut fonts = fontdb::Database::new();
        fonts.load_font_data(build_with_boxes(3, &[(3, 1, &map)], &names, None, &boxes));
        let fonts = FontSet::new(fonts);
        let glyph = |text| {
            let shaped = shape_text(text, "Parts", 100.0, &fonts).expect("shape");
            shaped.glyphs[0].clone()
        };
        let of_part = |ch| {
            let part = glyph("A").of_part(ch, ShapeStyle::default(), &fonts);
            part.expect("a part")
        };
        let (got, want) = (of_part('B'), glyph("B"));
        assert_eq!((got.glyph_id, got.x_advance), (2, want.x_advance));
        assert_eq!(got.ink, want.ink);
        assert_ne!(
            (want.x_advance, want.ink),
            (glyph("A").x_advance, glyph("A").ink)
        );
        assert_eq!(of_part('\u{200d}').glyph_id, 0);
    }
}
