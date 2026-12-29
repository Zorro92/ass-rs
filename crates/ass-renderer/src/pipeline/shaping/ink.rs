//! How wide the outlines of glyphs are, which libass measures lines by.

use ttf_parser::GlyphId;

use super::outline::glyph_outline;
use super::sized_face::SizedFace;
use super::vertical::turned_ink_x;
use super::{ShapedGlyph, SyntheticStyle};

/// Left and right edge of the outline of `glyph` in pixels from its own
/// position, or `None` when it has no ink.
pub(super) fn glyph_ink(
    face: &SizedFace<'_>,
    glyph: GlyphId,
    turned: bool,
    synthetic: SyntheticStyle,
) -> Option<(f32, f32)> {
    let (min, max) = if turned {
        turned_ink_x(&face.ttf, glyph)?
    } else if synthetic != SyntheticStyle::default() {
        let outline = glyph_outline(&face.ttf, glyph, face.scale)?;
        let ink = synthetic.apply(outline, &face.ttf, face.em_size)?.bounds();
        return Some((ink.left(), ink.right()));
    } else {
        let bbox = face.ttf.glyph_bounding_box(glyph)?;
        (f32::from(bbox.x_min), f32::from(bbox.x_max))
    };
    Some((min * face.scale, max * face.scale))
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
