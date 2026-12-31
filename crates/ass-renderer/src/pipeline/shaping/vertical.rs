//! Vertical text for `@` fonts, as libass draws it: a family name starting
//! with `@` turns on the `vert` and `vkna` font features, and every glyph of
//! a character from U+02F1 up is turned a quarter turn anticlockwise and
//! advances by the font's vertical advance. Lower characters (Latin) are
//! left as they are. A style or `\frz` angle of 270 then stands the line
//! upright, as in vertical Japanese subtitles.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use tiny_skia::Transform;
use ttf_parser::{Face, GlyphId};

use super::hinted_advance::HintedAdvances;
use super::script_runs::ScriptRun;
use super::shaping_fonts::StyledFont;

/// The first character whose glyph is turned in an `@` font.
const VERTICAL_LOWER_BOUND: u32 = 0x02F1;

/// Whether `family` asks for vertical text.
pub(super) fn is_vertical_family(family: &str) -> bool {
    family.starts_with('@')
}

/// Whether the glyph of `ch` is turned in an `@` font.
pub(super) fn turns(ch: char) -> bool {
    u32::from(ch) >= VERTICAL_LOWER_BOUND
}

/// Cut the `runs` of `text` between the characters that are turned in an `@` font
/// and those that aren't. As in libass, these are not shaped together, so a mark on
/// a Latin letter stands next to it.
pub(super) fn cut_turns(runs: Vec<ScriptRun>, text: &str) -> Vec<ScriptRun> {
    let mut parts = Vec::with_capacity(runs.len());
    for ScriptRun { range, script } in runs {
        let mut end = range.start;
        let characters: Vec<char> = text[range].chars().collect();
        parts.extend(
            characters
                .chunk_by(|&a, &b| turns(a) == turns(b))
                .map(|part| {
                    let start = end;
                    end += part.iter().map(|ch| ch.len_utf8()).sum::<usize>();
                    let range = start..end;
                    ScriptRun { range, script }
                }),
        );
    }
    parts
}

/// The vertical advance of `glyph` of `font`, which is parsed as `face`, in
/// font units: its `vmtx` advance, else
/// the typographic ascender less descender (what libass gets from a font
/// without vertical metrics), else the horizontal header's.
pub(super) fn vertical_advance(face: &Face<'_>, font: &StyledFont, glyph: GlyphId) -> i32 {
    font.height(face, glyph).unwrap_or_else(|| {
        let extent = font.typographic_extent(face);
        let (up, down) = extent.unwrap_or_else(|| font.extent(face));
        i32::from(up) - i32::from(down)
    })
}

/// The way of a glyph in an `@` font to where it lies on its side, in 64ths of
/// a pixel at the shaping size with y pointing down: a point `(x, y)` goes to
/// `(right + y, down - x)`, so the glyph lies with its top to the left.
pub(super) struct Turn {
    right: i64,
    down: i64,
    /// How long the lines along the turned glyph are.
    pub(super) line: i64,
}

impl Turn {
    pub(super) fn of(
        face: &Face<'_>,
        font: &StyledFont,
        glyph: GlyphId,
        advances: HintedAdvances,
    ) -> Self {
        let extent = font.typographic_extent(face);
        let descender = advances.height(extent.map_or(0, |(_, down)| down.into()));
        let advance = vertical_advance(face, font, glyph);
        Self {
            right: advances.exact(advance) + descender,
            down: -descender,
            line: advances.height(advance),
        }
    }

    /// The turn of an outline.
    pub(super) fn transform(&self) -> Transform {
        Transform::from_row(0.0, -1.0, 1.0, 0.0, self.right as f32, self.down as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::super::shape_text;
    use super::super::test_font::{build, Name};
    use super::{is_vertical_family, turns, Turn};
    use crate::pipeline::font_set::FontSet;
    use tiny_skia::Point;

    /// The places in `text` that the glyphs belong to, and whether each is in
    /// the font asked for instead of another one.
    fn clusters(family: &str, text: &str) -> Vec<(u32, bool)> {
        let main: [Name<'_>; 2] = [(1, 0, 1, b"Main"), (1, 0, 6, b"Main")];
        let other: [Name<'_>; 2] = [(1, 0, 1, b"Other"), (1, 0, 6, b"Other")];
        let mut fonts = fontdb::Database::new();
        let map = [(0x78, 1), (0x301, 2), (0x20, 3)];
        fonts.load_font_data(build(4, &[(3, 1, &map)], &main));
        let main = fonts.faces().next().expect("face").id;
        fonts.load_font_data(build(3, &[(3, 1, &[(0x42, 1), (0x20, 2)])], &other));
        let shaped = shape_text(text, family, 40.0, &FontSet::new(fonts)).expect("shape");
        let glyphs = shaped.glyphs.iter();
        glyphs
            .map(|glyph| (glyph.cluster, glyph.font_id == main))
            .collect()
    }

    /// Among them are marks on letters, which are turned, and invisible
    /// characters, which are in the font that was asked for then.
    #[test]
    fn upright_and_turned_characters_are_shaped_apart() {
        let text = "x\u{301}\u{301}";
        assert_eq!(clusters("Main", text), [(0, true); 3]);
        let apart = [(0, true), (1, true), (1, true)];
        assert_eq!(clusters("@Main", text), apart);
        let text = "B\u{2060}";
        assert_eq!(clusters("Main", text), [(0, false), (1, false)]);
        assert_eq!(clusters("@Main", text), [(0, false), (1, true)]);
    }

    #[test]
    fn only_at_families_are_vertical() {
        assert!(is_vertical_family("@Arial"));
        assert!(!is_vertical_family("Arial"));
    }

    #[test]
    fn glyphs_turn_from_u02f1() {
        assert!(!turns('\u{2F0}'));
        assert!(turns('\u{2F1}'));
        assert!(turns('あ'));
        assert!(!turns('A'));
    }

    #[test]
    fn the_turn_is_anticlockwise_on_screen() {
        let turn = Turn {
            right: 50,
            down: 7,
            line: 60,
        };
        let mut points = [Point::from_xy(1.0, 0.0), Point::from_xy(0.0, -1.0)];
        turn.transform().map_points(&mut points);
        assert_eq!(points[0], Point::from_xy(50.0, 6.0));
        assert_eq!(points[1], Point::from_xy(49.0, 7.0));
    }
}
