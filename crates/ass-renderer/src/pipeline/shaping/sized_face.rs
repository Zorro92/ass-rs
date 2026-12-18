//! A face scaled to an ASS font size, and shaping one run with it.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use crate::utils::RenderError;
use fontdb::ID as FontId;
use rustybuzz::{Direction, UnicodeBuffer};
use ttf_parser::GlyphId;

use super::charmap::Charmap;
use super::faces::LoadedFace;
use super::{FontMetrics, ShapedGlyph};

/// A face parsed for shaping and scaled so its ascender-to-descender box is
/// the ASS font size, as libass sizes every face of a font.
pub(super) struct SizedFace<'a> {
    pub(super) id: FontId,
    pub(super) ttf: ttf_parser::Face<'a>,
    shaper: rustybuzz::Face<'a>,
    charmap: Charmap<'a>,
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
            charmap: Charmap::of(&ttf),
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
        let units = if self.charmap.is_legacy() {
            self.legacy_run(text, direction)
        } else {
            self.harfbuzz_run(text, direction)
        };
        for (glyph_id, cluster, [x_offset, y_offset, x_advance, y_advance]) in units {
            glyphs.push(ShapedGlyph {
                glyph_id,
                x_position: cursor.0 + x_offset as f32 * scale,
                y_position: cursor.1 + y_offset as f32 * scale,
                x_offset: x_offset as f32 * scale,
                y_offset: y_offset as f32 * scale,
                x_advance: x_advance as f32 * scale,
                y_advance: y_advance as f32 * scale,
                cluster: cluster.saturating_add(cluster_offset),
                font_id: self.id,
                font_size: self.em_size,
            });
            cursor.0 += x_advance as f32 * scale;
            cursor.1 += y_advance as f32 * scale;
        }
    }

    /// Glyphs, clusters and positions in font units, shaped by rustybuzz.
    fn harfbuzz_run(&self, text: &str, direction: Option<Direction>) -> Vec<GlyphUnits> {
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        if let Some(direction) = direction {
            buffer.set_direction(direction);
        }
        let output = rustybuzz::shape(&self.shaper, &[], buffer);
        output
            .glyph_infos()
            .iter()
            .zip(output.glyph_positions())
            .map(|(info, pos)| {
                let position = [pos.x_offset, pos.y_offset, pos.x_advance, pos.y_advance];
                (info.glyph_id, info.cluster, position)
            })
            .collect()
    }

    /// One glyph per character with its advance width, for maps rustybuzz
    /// cannot read: each character is converted to the map's encoding, as
    /// libass does before its glyph lookup. Missing characters get glyph 0.
    fn legacy_run(&self, text: &str, direction: Option<Direction>) -> Vec<GlyphUnits> {
        let mut units: Vec<GlyphUnits> = text
            .char_indices()
            .map(|(offset, ch)| {
                let glyph = self.charmap.glyph(&self.ttf, ch).unwrap_or(GlyphId(0));
                let advance = self.ttf.glyph_hor_advance(glyph).map_or(0, i32::from);
                let cluster = u32::try_from(offset).unwrap_or(u32::MAX);
                (u32::from(glyph.0), cluster, [0, 0, advance, 0])
            })
            .collect();
        if direction == Some(Direction::RightToLeft) {
            units.reverse();
        }
        units
    }
}

/// A glyph id, its cluster, and its x/y offset and x/y advance in font units.
type GlyphUnits = (u32, u32, [i32; 4]);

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

#[cfg(test)]
mod tests {
    use super::super::faces::LoadedFace;
    use super::super::test_font::build;
    use super::SizedFace;
    use rustybuzz::Direction;

    /// Glyph ids, clusters, pen positions and advances of `text` shaped with
    /// a Shift-JIS font whose em is 1000 units, at 10 px.
    fn legacy(text: &str, direction: Option<Direction>) -> Vec<(u32, u32, f32, f32)> {
        let font = build(
            4,
            &[(3, 2, &[(0x97ED, 2), (0x41, 3)])],
            &[(1, 0, 1, b"Legacy"), (1, 0, 6, b"Legacy")],
        );
        let mut db = fontdb::Database::new();
        db.load_font_data(font);
        let id = db.faces().next().expect("face").id;
        let loaded = LoadedFace::load(&db, id).expect("load");
        let face = SizedFace::new(&loaded, 10.0).expect("size");
        let (mut glyphs, mut cursor) = (Vec::new(), (5.0, 0.0));
        face.shape_run(text, direction, 7, &mut glyphs, &mut cursor);
        assert!((cursor.0 - glyphs.iter().map(|g| g.x_advance).sum::<f32>() - 5.0).abs() < 1e-4);
        glyphs
            .iter()
            .map(|g| (g.glyph_id, g.cluster, g.x_position, g.x_advance))
            .collect()
    }

    #[test]
    fn legacy_maps_lay_out_one_glyph_per_character() {
        assert_eq!(
            legacy("麗Aש", None),
            [(2, 7, 5.0, 3.0), (3, 10, 8.0, 4.0), (0, 11, 12.0, 1.0)]
        );
    }

    #[test]
    fn right_to_left_legacy_runs_are_reversed() {
        let glyphs = legacy("麗A", Some(Direction::RightToLeft));
        assert_eq!(glyphs, [(3, 10, 5.0, 4.0), (2, 7, 9.0, 3.0)]);
    }
}
