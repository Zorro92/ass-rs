//! Glyphs as libass keeps them, before anything scales or turns them
//! (`ass_get_glyph_outline`).

use tiny_skia::Path;
use ttf_parser::{Face, GlyphId};

use super::glyph_outline::GlyphOutline;
use super::hinted_advance::HintedAdvances;
use super::vertical::Turn;
use super::{FontMetrics, ShapedGlyph, SyntheticStyle, TextLines};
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
    let turn = glyph.turned.then(|| Turn::of(face, id, advances));
    let outline = glyph_path(face, id, advances, glyph.synthetic, turn.as_ref());
    let advance = match &turn {
        Some(turn) => turn.advance,
        None => advances.exact(face.glyph_hor_advance(id).map_or(0, i32::from)),
    };
    let outline = lines.add_to(outline, face, advance as f32, advances.steps())?;
    SourceOutline::new(&outline)
}

/// The outline of `glyph` in the style that `synthetic` makes, turned by
/// `turn`, or `None` for a glyph without ink.
pub(super) fn glyph_path(
    face: &Face<'_>,
    glyph: GlyphId,
    advances: HintedAdvances,
    synthetic: SyntheticStyle,
    turn: Option<&Turn>,
) -> Option<Path> {
    let steps = advances.steps();
    let mut outline = GlyphOutline::of(face, glyph, steps)?;
    synthetic.apply(&mut outline, face, steps);
    let path = outline.path()?;
    match turn {
        Some(turn) => path.transform(turn.transform()),
        None => Some(path),
    }
}
