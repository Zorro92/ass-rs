//! Vertical text for `@` fonts, as libass draws it: a family name starting
//! with `@` turns on the `vert` and `vkna` font features, and every glyph of
//! a character from U+02F1 up is turned a quarter turn anticlockwise and
//! advances by the font's vertical advance. Lower characters (Latin) are
//! left as they are. A style or `\frz` angle of 270 then stands the line
//! upright, as in vertical Japanese subtitles.

use tiny_skia::Transform;
use ttf_parser::{Face, GlyphId};

use super::hinted_advance::HintedAdvances;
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

/// The vertical advance of `glyph` of `font`, which is parsed as `face`, in
/// font units: its `vmtx` advance, else
/// the typographic ascender less descender (what libass gets from a font
/// without vertical metrics), else the horizontal header's.
pub(super) fn vertical_advance(face: &Face<'_>, font: &StyledFont, glyph: GlyphId) -> i32 {
    font.height(face, glyph).unwrap_or_else(|| {
        match (face.typographic_ascender(), face.typographic_descender()) {
            (Some(ascender), Some(descender)) => i32::from(ascender) - i32::from(descender),
            _ => i32::from(face.ascender()) - i32::from(face.descender()),
        }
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
        let descender = face.typographic_descender().map_or(0, i32::from);
        let descender = advances.height(descender);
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
    use super::{is_vertical_family, turns, Turn};
    use tiny_skia::Point;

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
