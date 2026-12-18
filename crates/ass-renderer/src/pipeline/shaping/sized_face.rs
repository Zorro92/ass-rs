//! A face scaled to an ASS font size, and shaping one run with it.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use crate::utils::RenderError;
use fontdb::ID as FontId;
use rustybuzz::{Direction, UnicodeBuffer};

use super::faces::LoadedFace;
use super::{FontMetrics, ShapedGlyph};

/// A face parsed for shaping and scaled so its ascender-to-descender box is
/// the ASS font size, as libass sizes every face of a font.
pub(super) struct SizedFace<'a> {
    pub(super) id: FontId,
    pub(super) ttf: ttf_parser::Face<'a>,
    shaper: rustybuzz::Face<'a>,
    /// Em size in pixels.
    pub(super) em_size: f32,
    /// Pixels per font unit.
    pub(super) scale: f32,
    /// Ascender in pixels, above the baseline.
    pub(super) ascent: f32,
    /// Descender in pixels, negative below the baseline.
    pub(super) descent: f32,
}

impl<'a> SizedFace<'a> {
    /// Parse `face` and size it for `font_size`.
    pub(super) fn new(face: &'a LoadedFace, font_size: f32) -> Result<Self, RenderError> {
        let ttf = face.ttf()?;
        let metrics = FontMetrics::from_face(&ttf);
        let em_size = metrics.em_size(font_size);
        let scale = em_size / metrics.units_per_em;
        Ok(Self {
            id: face.id,
            shaper: face.shaper()?,
            ttf,
            em_size,
            scale,
            ascent: metrics.ascender * scale,
            descent: metrics.descender * scale,
        })
    }

    /// Shape `text` as one run, in `direction` when given (else the direction
    /// rustybuzz guesses from the script), and append its glyphs at `cursor`,
    /// advancing it. Clusters are offset by `cluster_offset` so they index the
    /// whole shaped text.
    pub(super) fn shape_run(
        &self,
        text: &str,
        direction: Option<Direction>,
        cluster_offset: u32,
        glyphs: &mut Vec<ShapedGlyph>,
        cursor: &mut (f32, f32),
    ) {
        let scale = self.scale;
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        if let Some(direction) = direction {
            buffer.set_direction(direction);
        }
        let output = rustybuzz::shape(&self.shaper, &[], buffer);
        for (info, pos) in output.glyph_infos().iter().zip(output.glyph_positions()) {
            glyphs.push(ShapedGlyph {
                glyph_id: info.glyph_id,
                x_position: cursor.0 + pos.x_offset as f32 * scale,
                y_position: cursor.1 + pos.y_offset as f32 * scale,
                x_offset: pos.x_offset as f32 * scale,
                y_offset: pos.y_offset as f32 * scale,
                x_advance: pos.x_advance as f32 * scale,
                y_advance: pos.y_advance as f32 * scale,
                cluster: info.cluster.saturating_add(cluster_offset),
                font_id: self.id,
                font_size: self.em_size,
            });
            cursor.0 += pos.x_advance as f32 * scale;
            cursor.1 += pos.y_advance as f32 * scale;
        }
    }
}

/// Ink extents: the union of each glyph's outline bbox placed at its pen
/// position, or `None` when no glyph has ink. libass wraps on ink width
/// (`x_max - x_min`), which is narrower than the advance sum by the side
/// bearings, enough to flip a borderline line's break count.
pub(super) fn ink_extents(glyphs: &[ShapedGlyph], faces: &[SizedFace<'_>]) -> Option<(f32, f32)> {
    glyphs
        .iter()
        .filter_map(|glyph| {
            let face = faces.iter().find(|face| face.id == glyph.font_id)?;
            let bbox = face
                .ttf
                .glyph_bounding_box(ttf_parser::GlyphId(glyph.glyph_id as u16))?;
            Some((
                glyph.x_position + f32::from(bbox.x_min) * face.scale,
                glyph.x_position + f32::from(bbox.x_max) * face.scale,
            ))
        })
        .reduce(|(min, max), (lo, hi)| (min.min(lo), max.max(hi)))
}
