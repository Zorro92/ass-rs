//! A face scaled to an ASS font size, and shaping one run with it.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use core::ops::Range;

use crate::utils::RenderError;
use fontdb::ID as FontId;
use rustybuzz::{Direction, Feature, Script, UnicodeBuffer};

use super::charmap::Charmap;
use super::faces::LoadedFace;
use super::hinted_advance::HintedAdvances;
use super::ink::glyph_ink;
use super::legacy_layout::{legacy_units, GlyphUnits};
use super::script_language::run_language;
use super::vertical::{turns, vertical_advance};
use super::{FontMetrics, ShapeStyle, ShapedGlyph, SyntheticStyle};

/// What the runs of a text are shaped with, whichever face they use.
pub(super) struct RunFeatures {
    /// The font features to turn on or off.
    pub(super) features: Vec<Feature>,
    /// Whether the font is an `@` font, whose glyphs are turned.
    pub(super) vertical: bool,
    /// The language that the script's header names.
    pub(super) language: Option<[u8; 2]>,
}

/// A part of a text that is shaped as one.
pub(super) struct TextPiece {
    /// Its bytes in the text.
    pub(super) range: Range<usize>,
    /// Its direction, or `None` for the one rustybuzz guesses from the script.
    pub(super) direction: Option<Direction>,
    /// Its script, or `None` when it has only characters of no certain one.
    pub(super) script: Option<Script>,
}

/// A face parsed for shaping and scaled so its ascender-to-descender box is
/// the ASS font size, as libass sizes every face of a font.
pub(super) struct SizedFace<'a> {
    pub(super) id: FontId,
    pub(super) ttf: ttf_parser::Face<'a>,
    shaper: rustybuzz::Face<'a>,
    charmap: Charmap<'a>,
    pub(super) advances: HintedAdvances,
    /// The ASS font size.
    pub(super) font_size: f32,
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
        let advances = HintedAdvances::of(&ttf, &metrics);
        let em_size = metrics.em_size(font_size);
        let scale = em_size / metrics.units_per_em;
        Ok(Self {
            id: face.id,
            shaper: face.shaper()?,
            charmap: Charmap::of(&ttf),
            advances,
            font_size,
            synthetic: SyntheticStyle::missing(&ttf, style.weight, style.italic),
            ttf,
            em_size,
            scale,
            ascent: advances.line_part(metrics.ascender, font_size),
            descent: advances.line_part(metrics.descender, font_size),
        })
    }

    /// Shape a `piece` of `text` and append its glyphs at `cursor`, advancing
    /// it. Clusters index the whole text. Font units point up and pixels down, so vertical
    /// offsets and advances change sign. In an `@` font the glyphs of
    /// characters from U+02F1 up are turned and advance by their vertical
    /// advance. A mark without an advance stays as far from the start of its
    /// letter as the font says, whatever the letter's advance is rounded to.
    pub(super) fn shape_run(
        &self,
        text: &str,
        piece: &TextPiece,
        with: &RunFeatures,
        glyphs: &mut Vec<ShapedGlyph>,
        cursor: &mut (f32, f32),
    ) {
        let scale = self.scale;
        let cluster_offset = u32::try_from(piece.range.start).unwrap_or(u32::MAX);
        let text = &text[piece.range.clone()];
        let units = if self.charmap.is_legacy() {
            legacy_units(&self.ttf, self.charmap, text, piece.direction)
        } else {
            self.harfbuzz_run(text, piece, with)
        };
        let mut letter = (u32::MAX, 0.0);
        for (glyph_id, cluster, [x_offset, y_offset, x_advance, y_advance]) in units {
            let turned = with.vertical
                && text
                    .get(cluster as usize..)
                    .and_then(|rest| rest.chars().next())
                    .is_some_and(turns);
            let id = ttf_parser::GlyphId(glyph_id as u16);
            let (own, shaped) = if turned {
                let advance = vertical_advance(&self.ttf, id) as i32;
                (advance, advance)
            } else {
                let own = self.ttf.glyph_hor_advance(id).map_or(0, i32::from);
                (own, x_advance)
            };
            let x_advance = self.advances.pixels(own, shaped, self.font_size);
            if letter.0 != cluster {
                letter = (cluster, 0.0);
            }
            let grown = if shaped == 0 { letter.1 } else { 0.0 };
            letter.1 += x_advance - shaped as f32 * scale;
            let x_offset = x_offset as f32 * scale - grown;
            glyphs.push(ShapedGlyph {
                glyph_id,
                x_position: cursor.0 + x_offset,
                y_position: cursor.1 - y_offset as f32 * scale,
                x_offset,
                y_offset: -y_offset as f32 * scale,
                x_advance,
                y_advance: -y_advance as f32 * scale,
                cluster: cluster.saturating_add(cluster_offset),
                font_id: self.id,
                font_size: self.em_size,
                size: self.font_size,
                ascent: self.ascent,
                descent: self.descent,
                turned,
                synthetic: self.synthetic,
                ink: glyph_ink(self, id, turned, self.synthetic),
            });
            cursor.0 += x_advance;
            cursor.1 -= y_advance as f32 * scale;
        }
    }

    /// Glyphs, clusters and positions in font units of `text`, shaped by
    /// rustybuzz in the direction and script of `piece`.
    fn harfbuzz_run(&self, text: &str, piece: &TextPiece, with: &RunFeatures) -> Vec<GlyphUnits> {
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        if let Some(direction) = piece.direction {
            buffer.set_direction(direction);
        }
        if let Some(script) = piece.script {
            buffer.set_script(script);
        }
        if let Some(language) = run_language(with.language, piece.script) {
            buffer.set_language(language);
        }
        let output = rustybuzz::shape(&self.shaper, &with.features, buffer);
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

#[cfg(test)]
mod tests {
    use super::super::faces::LoadedFace;
    use super::super::test_font::{build, build_with_boxes, Name};
    use super::super::{ShapeStyle, ShapedGlyph};
    use super::{RunFeatures, SizedFace, TextPiece};
    use rustybuzz::Direction;

    /// Family and PostScript names, which fontdb needs to load a face.
    const NAMES: &[Name<'_>] = &[(1, 0, 1, b"Legacy"), (1, 0, 6, b"Legacy")];

    /// `text` shaped at `size` from `font`, whose em is 1000 units.
    fn shape(
        font: Vec<u8>,
        text: &str,
        direction: Option<Direction>,
        size: f32,
    ) -> Vec<ShapedGlyph> {
        let mut db = fontdb::Database::new();
        db.load_font_data(font);
        let id = db.faces().next().expect("face").id;
        let loaded = LoadedFace::load(&db, id).expect("load");
        let face = SizedFace::new(&loaded, size, ShapeStyle::default()).expect("size");
        let (mut glyphs, mut cursor) = (Vec::new(), (5.0, 0.0));
        let with = RunFeatures {
            features: Vec::new(),
            vertical: false,
            language: None,
        };
        let piece = TextPiece {
            range: 7..7 + text.len(),
            direction,
            script: None,
        };
        let text = format!("1234567{text}");
        face.shape_run(&text, &piece, &with, &mut glyphs, &mut cursor);
        assert!((cursor.0 - glyphs.iter().map(|g| g.x_advance).sum::<f32>() - 5.0).abs() < 1e-4);
        glyphs
    }

    /// Glyph ids, clusters, pen positions and advances of `text` shaped with
    /// a Shift-JIS font at the size of 256 where advances are whole pixels.
    fn legacy(text: &str, direction: Option<Direction>) -> Vec<(u32, u32, f32, f32)> {
        let font = build(4, &[(3, 2, &[(0x97ED, 2), (0x41, 3)])], NAMES);
        let glyphs = shape(font, text, direction, 256.0);
        glyphs
            .iter()
            .map(|g| (g.glyph_id, g.cluster, g.x_position, g.x_advance))
            .collect()
    }

    #[test]
    fn legacy_maps_lay_out_one_glyph_per_character() {
        assert_eq!(
            legacy("麗Aש", None),
            [
                (2, 7, 5.0, 77.0),
                (3, 10, 82.0, 102.0),
                (0, 11, 184.0, 26.0)
            ]
        );
    }

    #[test]
    fn right_to_left_legacy_runs_are_reversed() {
        let glyphs = legacy("麗A", Some(Direction::RightToLeft));
        assert_eq!(glyphs, [(3, 10, 5.0, 102.0), (2, 7, 107.0, 77.0)]);
    }

    #[test]
    fn marks_raised_in_font_units_go_up_on_screen() {
        let map = [(0xF149, 1), (0xF150, 2), (0xF1C4, 3)];
        let boxes = [[0; 4], [0, 0, 200, 400], [0, 0, 300, 400], [10, 0, 110, 50]];
        let font = build_with_boxes(4, &[(3, 0, &map)], NAMES, Some(178), &boxes);
        let glyphs = shape(font, "بَج", None, 10.0);
        let fatha = &glyphs[1];
        assert_eq!(fatha.glyph_id, 3);
        assert!((fatha.y_position + 4.62).abs() < 1e-4);
        assert!((fatha.y_offset + 4.62).abs() < 1e-4);
    }
}
