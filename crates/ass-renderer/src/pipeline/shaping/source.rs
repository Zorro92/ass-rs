//! Glyphs as libass keeps them, before anything scales or turns them
//! (`ass_get_glyph_outline`).

use ttf_parser::{Face, GlyphId};

use super::hinted_advance::HintedAdvances;
use super::outline::glyph_outline;
use super::vertical::Turn;
use super::{FontMetrics, ShapedGlyph, TextLines};
use crate::pipeline::outline::SourceOutline;

/// The outline of `glyph` of `face`, with the `lines` along it, or `None` when
/// nothing is drawn for it.
pub(super) fn source_outline(
    glyph: &ShapedGlyph,
    face: &Face<'_>,
    lines: TextLines,
) -> Option<SourceOutline> {
    let id = GlyphId(glyph.glyph_id as u16);
    let advances = HintedAdvances::of(face, &FontMetrics::from_face(face));
    let steps = advances.steps();
    let turn = glyph.turned.then(|| Turn::of(face, id, advances));
    let outline = glyph_outline(face, id, steps).and_then(|outline| {
        let outline = glyph.synthetic.apply(outline, face, steps)?;
        match &turn {
            Some(turn) => outline.transform(turn.transform()),
            None => Some(outline),
        }
    });
    let advance = match &turn {
        Some(turn) => turn.advance,
        None => advances.exact(face.glyph_hor_advance(id).map_or(0, i32::from)),
    };
    let outline = lines.add_to(outline, face, advance as f32, steps)?;
    SourceOutline::new(&outline)
}
