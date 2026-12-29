//! How wide the outlines of glyphs are, which libass measures lines by.

use ttf_parser::GlyphId;

use super::hinted_advance::unit_size;
use super::sized_face::SizedFace;
use super::source::glyph_path;
use super::vertical::Turn;
use super::{ShapedGlyph, SyntheticStyle};

/// Left and right edge of the outline of `glyph` in pixels from its own
/// position, or `None` when it has no ink.
pub(super) fn glyph_ink(
    face: &SizedFace<'_>,
    glyph: GlyphId,
    turned: bool,
    synthetic: SyntheticStyle,
) -> Option<(f32, f32)> {
    let is_plain = !turned && synthetic == SyntheticStyle::default();
    if is_plain {
        let bbox = face.ttf.glyph_bounding_box(glyph)?;
        let column = |units: i16| f32::from(units) * face.scale;
        return Some((column(bbox.x_min), column(bbox.x_max)));
    }
    let turn = turned.then(|| Turn::of(&face.ttf, glyph, face.advances));
    let outline = glyph_path(&face.ttf, glyph, face.advances, synthetic, turn.as_ref())?;
    let bounds = outline.bounds();
    let column = |units: f32| units * unit_size(face.font_size) as f32;
    Some((column(bounds.left()), column(bounds.right())))
}

/// Ink extents: the union of the outlines of `glyphs` where they are placed,
/// or `None` when no glyph has ink. libass wraps on ink width
/// (`x_max - x_min`), which is narrower than the advance sum by the side
/// bearings, enough to flip a borderline line's break count.
pub(super) fn ink_extents(glyphs: &[ShapedGlyph]) -> Option<(f32, f32)> {
    glyphs
        .iter()
        .filter_map(|glyph| {
            let (left, right) = glyph.ink?;
            Some((glyph.x_position + left, glyph.x_position + right))
        })
        .reduce(|(min, max), (left, right)| (min.min(left), max.max(right)))
}
