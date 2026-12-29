//! A face scaled to an ASS font size, and shaping one run with it.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use crate::utils::RenderError;
use fontdb::ID as FontId;
use rustybuzz::{Direction, Feature, UnicodeBuffer};

use super::charmap::Charmap;
use super::faces::LoadedFace;
use super::legacy_layout::{legacy_units, GlyphUnits};
use super::outline::glyph_outline;
use super::vertical::{turned_ink_x, turns, vertical_advance};
use super::{FontMetrics, ShapeStyle, ShapedGlyph, SyntheticStyle};

/// What the runs of a text are shaped with, whichever face they use.
pub(super) struct RunFeatures {
    /// The font features to turn on or off.
    pub(super) features: Vec<Feature>,
    /// Whether the font is an `@` font, whose glyphs are turned.
    pub(super) vertical: bool,
}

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
    /// What the face lacks of the style asked for.
    synthetic: SyntheticStyle,
}

impl<'a> SizedFace<'a> {
    /// Parse `face` and size it for `font_size`, to be drawn in `style`.
    pub(super) fn new(
        face: &'a LoadedFace,
        font_size: f32,
        style: ShapeStyle,
    ) -> Result<Self, RenderError> {
        let ttf = face.ttf()?;
        let metrics = FontMetrics::from_face(&ttf);
        let em_size = metrics.em_size(font_size);
        let scale = em_size / metrics.units_per_em;
        Ok(Self {
            id: face.id,
            shaper: face.shaper()?,
            charmap: Charmap::of(&ttf),
            synthetic: SyntheticStyle::missing(&ttf, style.bold, style.italic),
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
    /// whole shaped text. Font units point up and pixels down, so vertical
    /// offsets and advances change sign. In an `@` font the glyphs of
    /// characters from U+02F1 up are turned and advance by their vertical
    /// advance.
    pub(super) fn shape_run(
        &self,
        text: &str,
        direction: Option<Direction>,
        cluster_offset: u32,
        with: &RunFeatures,
        glyphs: &mut Vec<ShapedGlyph>,
        cursor: &mut (f32, f32),
    ) {
        let scale = self.scale;
        let units = if self.charmap.is_legacy() {
            legacy_units(&self.ttf, self.charmap, text, direction)
        } else {
            self.harfbuzz_run(text, direction, &with.features)
        };
        for (glyph_id, cluster, [x_offset, y_offset, x_advance, y_advance]) in units {
            let turned = with.vertical
                && text
                    .get(cluster as usize..)
                    .and_then(|rest| rest.chars().next())
                    .is_some_and(turns);
            let x_advance = if turned {
                vertical_advance(&self.ttf, ttf_parser::GlyphId(glyph_id as u16))
            } else {
                x_advance as f32
            };
            glyphs.push(ShapedGlyph {
                glyph_id,
                x_position: cursor.0 + x_offset as f32 * scale,
                y_position: cursor.1 - y_offset as f32 * scale,
                x_offset: x_offset as f32 * scale,
                y_offset: -y_offset as f32 * scale,
                x_advance: x_advance * scale,
                y_advance: -y_advance as f32 * scale,
                cluster: cluster.saturating_add(cluster_offset),
                font_id: self.id,
                font_size: self.em_size,
                ascent: self.ascent,
                descent: self.descent,
                turned,
                synthetic: self.synthetic,
            });
            cursor.0 += x_advance * scale;
            cursor.1 -= y_advance as f32 * scale;
        }
    }

    /// Glyphs, clusters and positions in font units, shaped by rustybuzz,
    /// with `features`.
    fn harfbuzz_run(
        &self,
        text: &str,
        direction: Option<Direction>,
        features: &[Feature],
    ) -> Vec<GlyphUnits> {
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        if let Some(direction) = direction {
            buffer.set_direction(direction);
        }
        let output = rustybuzz::shape(&self.shaper, features, buffer);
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
            let id = ttf_parser::GlyphId(glyph.glyph_id as u16);
            let (min, max) = if glyph.turned {
                turned_ink_x(&face.ttf, id)?
            } else if glyph.synthetic != SyntheticStyle::default() {
                let outline = glyph_outline(&face.ttf, id, face.scale)?;
                let outline = glyph.synthetic.apply(outline, &face.ttf, face.em_size)?;
                let ink = outline.bounds();
                return Some((
                    glyph.x_position + ink.left(),
                    glyph.x_position + ink.right(),
                ));
            } else {
                let bbox = face.ttf.glyph_bounding_box(id)?;
                (f32::from(bbox.x_min), f32::from(bbox.x_max))
            };
            Some((
                glyph.x_position + min * face.scale,
                glyph.x_position + max * face.scale,
            ))
        })
        .reduce(|(min, max), (lo, hi)| (min.min(lo), max.max(hi)))
}

#[cfg(test)]
mod tests {
    use super::super::faces::LoadedFace;
    use super::super::test_font::{build, build_with_boxes, Name};
    use super::super::{ShapeStyle, ShapedGlyph};
    use super::{RunFeatures, SizedFace};
    use rustybuzz::Direction;

    /// Family and PostScript names, which fontdb needs to load a face.
    const NAMES: &[Name<'_>] = &[(1, 0, 1, b"Legacy"), (1, 0, 6, b"Legacy")];

    /// `text` shaped at 10 px from `font`, whose em is 1000 units.
    fn shape(font: Vec<u8>, text: &str, direction: Option<Direction>) -> Vec<ShapedGlyph> {
        let mut db = fontdb::Database::new();
        db.load_font_data(font);
        let id = db.faces().next().expect("face").id;
        let loaded = LoadedFace::load(&db, id).expect("load");
        let face = SizedFace::new(&loaded, 10.0, ShapeStyle::default()).expect("size");
        let (mut glyphs, mut cursor) = (Vec::new(), (5.0, 0.0));
        let with = RunFeatures {
            features: Vec::new(),
            vertical: false,
        };
        face.shape_run(text, direction, 7, &with, &mut glyphs, &mut cursor);
        assert!((cursor.0 - glyphs.iter().map(|g| g.x_advance).sum::<f32>() - 5.0).abs() < 1e-4);
        glyphs
    }

    /// Glyph ids, clusters, pen positions and advances of `text` shaped with
    /// a Shift-JIS font.
    fn legacy(text: &str, direction: Option<Direction>) -> Vec<(u32, u32, f32, f32)> {
        let font = build(4, &[(3, 2, &[(0x97ED, 2), (0x41, 3)])], NAMES);
        let glyphs = shape(font, text, direction);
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

    #[test]
    fn marks_raised_in_font_units_go_up_on_screen() {
        let map = [(0xF149, 1), (0xF150, 2), (0xF1C4, 3)];
        let boxes = [[0; 4], [0, 0, 200, 400], [0, 0, 300, 400], [10, 0, 110, 50]];
        let font = build_with_boxes(4, &[(3, 0, &map)], NAMES, Some(178), &boxes);
        let glyphs = shape(font, "بَج", None);
        let fatha = &glyphs[1];
        assert_eq!(fatha.glyph_id, 3);
        assert!((fatha.y_position + 4.62).abs() < 1e-4);
        assert!((fatha.y_offset + 4.62).abs() < 1e-4);
    }
}
