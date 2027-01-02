//! How wide the outlines of glyphs are, which libass measures lines by.

use read_fonts::types::GlyphId;

use super::sized_face::SizedFace;
use super::source::Source;
use super::{ShapedGlyph, SyntheticStyle};

/// Left and right edge of the outline of `glyph` from its own position, in 64ths
/// of a pixel at the shaping size, or `None` when it has no ink. It has the style
/// that `synthetic` makes and the lines along the text.
pub(super) fn glyph_ink(
    face: &SizedFace<'_>,
    glyph: GlyphId,
    turned: bool,
    synthetic: SyntheticStyle,
) -> Option<(i64, i64)> {
    let source = Source {
        font: &face.font,
        advances: face.advances,
        synthetic,
        lines: face.lines,
    };
    let bounds = source.outline(glyph, turned)?.bounds();
    let column = |units: f32| units.round() as i64;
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
