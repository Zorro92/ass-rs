//! Vertical text for `@` fonts, as libass draws it: a family name starting
//! with `@` turns on the `vert` and `vkna` font features, and every glyph of
//! a character from U+02F1 up is turned a quarter turn anticlockwise and
//! advances by the font's vertical advance. Lower characters (Latin) are
//! left as they are. A style or `\frz` angle of 270 then stands the line
//! upright, as in vertical Japanese subtitles.

use rustybuzz::Feature;
use tiny_skia::Transform;
use ttf_parser::{Face, GlyphId, Tag};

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

/// The font features `@` fonts shape with.
pub(super) fn vertical_features() -> [Feature; 2] {
    [
        Feature::new(Tag::from_bytes(b"vert"), 1, ..),
        Feature::new(Tag::from_bytes(b"vkna"), 1, ..),
    ]
}

/// The vertical advance of `glyph` in font units: its `vmtx` advance, else
/// the typographic ascender less descender (what libass gets from a font
/// without vertical metrics), else the horizontal header's.
pub(super) fn vertical_advance(face: &Face<'_>, glyph: GlyphId) -> f32 {
    face.glyph_ver_advance(glyph).map_or_else(
        || match (face.typographic_ascender(), face.typographic_descender()) {
            (Some(ascender), Some(descender)) => f32::from(ascender) - f32::from(descender),
            _ => f32::from(face.ascender()) - f32::from(face.descender()),
        },
        f32::from,
    )
}

/// Where a turned glyph's outline goes, in font units with y pointing down:
/// a point `(x, y)` goes to `(offset_x + y, offset_y - x)`, so the glyph
/// lies with its top to the left.
struct TurnOffsets {
    offset_x: f32,
    offset_y: f32,
}

fn turn_offsets(face: &Face<'_>, glyph: GlyphId) -> TurnOffsets {
    let descender = face.typographic_descender().map_or(0.0, f32::from);
    TurnOffsets {
        offset_x: vertical_advance(face, glyph) + descender,
        offset_y: -descender,
    }
}

/// The transform that turns `glyph`'s outline, already in pixels with y
/// down at `scale` pixels per font unit.
pub(super) fn turn_transform(face: &Face<'_>, glyph: GlyphId, scale: f32) -> Transform {
    let offsets = turn_offsets(face, glyph);
    Transform::from_row(
        0.0,
        -1.0,
        1.0,
        0.0,
        offsets.offset_x * scale,
        offsets.offset_y * scale,
    )
}

/// Horizontal ink extent of turned `glyph` in font units, from the pen.
pub(super) fn turned_ink_x(face: &Face<'_>, glyph: GlyphId) -> Option<(f32, f32)> {
    let bbox = face.glyph_bounding_box(glyph)?;
    let offset_x = turn_offsets(face, glyph).offset_x;
    Some((
        offset_x - f32::from(bbox.y_max),
        offset_x - f32::from(bbox.y_min),
    ))
}

#[cfg(test)]
mod tests {
    use super::{is_vertical_family, turns};
    use tiny_skia::{Point, Transform};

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
        let turn = Transform::from_row(0.0, -1.0, 1.0, 0.0, 0.0, 0.0);
        let mut points = [Point::from_xy(1.0, 0.0), Point::from_xy(0.0, -1.0)];
        turn.map_points(&mut points);
        assert_eq!(points[0], Point::from_xy(0.0, -1.0));
        assert_eq!(points[1], Point::from_xy(-1.0, 0.0));
    }
}
