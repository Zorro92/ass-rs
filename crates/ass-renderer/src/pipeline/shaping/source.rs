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
    let source = Source {
        face,
        font,
        advances: HintedAdvances::of(face, &FontMetrics::of(face, font), glyph.size),
        synthetic: glyph.synthetic,
        lines,
    };
    SourceOutline::new(&source.outline(GlyphId(glyph.glyph_id as u16), glyph.turned)?)
}

/// What the outlines of a text are made of.
pub(super) struct Source<'a> {
    pub(super) face: &'a Face<'a>,
    /// The same as `face`.
    pub(super) font: &'a StyledFont,
    pub(super) advances: HintedAdvances,
    /// The style that is made of the glyphs.
    pub(super) synthetic: SyntheticStyle,
    /// The lines along them.
    pub(super) lines: TextLines,
}

impl Source<'_> {
    /// The outline of `glyph`, which may be `turned`, or `None` when nothing is
    /// drawn for it.
    pub(super) fn outline(&self, glyph: GlyphId, turned: bool) -> Option<Path> {
        let (face, font, advances) = (self.face, self.font, self.advances);
        let turn = turned.then(|| Turn::of(face, font, glyph, advances));
        let outline = self.glyph_path(glyph, turn.as_ref());
        if self.lines == TextLines::default() {
            return outline;
        }
        let length = match &turn {
            Some(turn) => turn.line,
            None => length(font, glyph.0, advances.factor())
                .unwrap_or_else(|| advances.exact(font.width(face, glyph))),
        };
        let steps = advances.height_steps();
        self.lines
            .add_to(outline, (face, font), length as f32, steps)
    }

    fn glyph_path(&self, glyph: GlyphId, turn: Option<&Turn>) -> Option<Path> {
        let mut outline = GlyphOutline::of(self.font, glyph, self.advances.factor())?;
        let steps = self.advances.height_steps();
        self.synthetic.apply(&mut outline, self.face, steps);
        let path = outline.path()?;
        match turn {
            Some(turn) => path.transform(turn.transform()),
            None => Some(path),
        }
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
