//! Glyphs as libass keeps them, before anything scales or turns them
//! (`ass_get_glyph_outline`).

use tiny_skia::Path;
use ttf_parser::{Face, GlyphId};

use super::font_outline::length;
use super::glyph_outline::GlyphOutline;
use super::hinted_advance::HintedAdvances;
use super::shaping_fonts::StyledFont;
use super::vertical::Turn;
use super::{FontMetrics, ShapedGlyph, SyntheticStyle, TextLines};
use crate::pipeline::outline::SourceOutline;

/// The outline of `glyph` of `face`, which is `font`, with the `lines` along it,
/// or `None` when nothing is drawn for it.
pub(super) fn source_outline(
    glyph: &ShapedGlyph,
    face: &Face<'_>,
    font: &StyledFont,
    lines: TextLines,
) -> Option<SourceOutline> {
    let id = GlyphId(glyph.glyph_id as u16);
    let advances = HintedAdvances::of(face, &FontMetrics::from_face(face), glyph.size);
    let turn = glyph.turned.then(|| Turn::of(face, font, id, advances));
    let outline = glyph_path(face, font, id, advances, glyph.synthetic, turn.as_ref());
    if lines == TextLines::default() {
        return SourceOutline::new(&outline?);
    }
    let length = match &turn {
        Some(turn) => turn.line,
        None => length(font, id.0, advances.factor())
            .unwrap_or_else(|| advances.exact(font.width(face, id))),
    };
    let outline = lines.add_to(outline, face, length as f32, advances.height_steps())?;
    SourceOutline::new(&outline)
}

/// The outline of `glyph` in the style that `synthetic` makes, turned by
/// `turn`, or `None` for a glyph without ink.
pub(super) fn glyph_path(
    face: &Face<'_>,
    font: &StyledFont,
    glyph: GlyphId,
    advances: HintedAdvances,
    synthetic: SyntheticStyle,
    turn: Option<&Turn>,
) -> Option<Path> {
    let mut outline = GlyphOutline::of(font, glyph, advances.factor())?;
    synthetic.apply(&mut outline, face, advances.height_steps());
    let path = outline.path()?;
    match turn {
        Some(turn) => path.transform(turn.transform()),
        None => Some(path),
    }
}

#[cfg(test)]
mod tests {
    use super::super::faces::LoadedFace;
    use super::super::test_font::build_with_boxes;
    use super::super::{shape_text, GlyphSize, TextLines};
    use super::source_outline;
    use crate::pipeline::font_set::FontSet;
    use fontdb::Database;

    /// The edges of the outline of `ch` at a font size of 0 in the font that
    /// `db` has for `family`.
    fn edges(db: Database, family: &str, ch: char, lines: TextLines) -> [f32; 4] {
        let fonts = FontSet::new(db);
        let size = GlyphSize::scaled(0.0, (1.0, 1.0));
        let shaped = shape_text(&ch.to_string(), family, size, &fonts).expect("shape");
        let glyph = &shaped.glyphs[0];
        let face = LoadedFace::load(&fonts, glyph.font_id).expect("load");
        let font = face.shaping_font(&fonts).expect("font");
        let outline = source_outline(glyph, &face.ttf().expect("face"), &font, lines);
        let bounds = outline.expect("outline").path().bounds();
        [bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]
    }

    /// A font with a box from (10, 0) to (110, 500) for two characters. Its
    /// descender is 200 units and its ascender 0.
    fn boxes() -> Database {
        let names: &[(u16, u16, u16, &[u8])] = &[(1, 0, 1, b"Box"), (1, 0, 6, b"Box")];
        let map = [('A' as u16, 1), ('中' as u16, 1)];
        let boxes = [[0; 4], [10, 0, 110, 500]];
        let mut font = build_with_boxes(2, &[(3, 1, &map)], names, Some(0), &boxes);
        let os2 = usize::from(font[22]) << 8 | usize::from(font[23]);
        font[os2 + 70..os2 + 72].copy_from_slice(&(-200_i16).to_be_bytes());
        let mut db = Database::new();
        db.load_font_data(font);
        db
    }

    #[test]
    fn outlines_are_in_font_units_at_a_size_of_zero() {
        let edges = edges(boxes(), "Box", 'A', TextLines::default());
        assert_eq!(edges, [10.0, -500.0, 110.0, 0.0]);
    }

    /// They would be moved by the descender otherwise.
    #[test]
    fn glyphs_turn_about_the_baseline_at_a_size_of_zero() {
        let edges = edges(boxes(), "@Box", '中', TextLines::default());
        assert_eq!(edges, [200.0 - 500.0, -110.0, 200.0, -10.0]);
    }

    #[test]
    fn lines_are_flat_at_a_size_of_zero() {
        let mut db = Database::new();
        db.load_system_fonts();
        let lines = TextLines {
            underline: true,
            strikeout: false,
        };
        let plain = edges(db.clone(), "Arial", 'H', TextLines::default());
        let [left, top, right, bottom] = edges(db, "Arial", 'H', lines);
        assert_eq!([left, top, bottom], [0.0, plain[1], 0.0]);
        assert!(right > plain[2]);
    }
}
