//! A face scaled to an ASS font size, and shaping one run with it.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};

use core::ops::Range;

use crate::pipeline::font_set::FontSet;
use crate::utils::RenderError;
use fontdb::ID as FontId;
use rustybuzz::{Direction, Feature, Script, UnicodeBuffer};
use ttf_parser::GlyphId;

use super::auto_hinter::AutoHinters;
use super::faces::LoadedFace;
use super::hinted_advance::{is_hinted_by_code, HintedAdvances};
use super::ink::glyph_ink;
use super::joiners::joiners_around;
use super::mark_offsets::{letter_offsets, LetterGlyph};
use super::script_language::run_language;
use super::shaping_tables::Shapers;
use super::vertical::{turns, vertical_advance};
use super::{FontMetrics, GlyphSize, ShapeStyle, ShapedGlyph, SyntheticStyle, TextFlow};

/// A glyph id, its cluster, and its x/y offset and x/y advance in font units.
type GlyphUnits = (u32, u32, [i32; 4]);

/// What the runs of a text are shaped with, whichever face they use.
pub(super) struct RunFeatures<'a> {
    /// The font features to turn on or off.
    pub(super) features: Vec<Feature>,
    /// Whether the font is an `@` font, whose glyphs are turned.
    pub(super) vertical: bool,
    /// The language that the script's header names.
    pub(super) language: Option<[u8; 2]>,
    /// What is around the text, if it counts.
    pub(super) flow: Option<&'a TextFlow>,
}

/// A part of a text that is shaped as one.
pub(super) struct TextPiece {
    /// Its bytes in the text.
    pub(super) range: Range<usize>,
    pub(super) direction: Direction,
    /// Its script, or `None` when it has only characters of no certain one.
    pub(super) script: Option<Script>,
}

/// A face parsed for shaping and scaled so its ascender-to-descender box is
/// the ASS font size, as libass sizes every face of a font.
pub(super) struct SizedFace<'a> {
    pub(super) id: FontId,
    face: &'a LoadedFace,
    /// What hints the face if it has no code for that.
    auto_hinters: Option<&'a AutoHinters>,
    pub(super) ttf: ttf_parser::Face<'a>,
    shapers: Shapers<'a>,
    pub(super) advances: HintedAdvances,
    /// The ASS font size.
    pub(super) size: GlyphSize,
    /// The height of the em in pixels.
    pub(super) em_size: f32,
    /// Ascender in pixels, above the baseline.
    pub(super) ascent: f32,
    /// Descender in pixels, negative below the baseline.
    pub(super) descent: f32,
    /// What the face lacks of the style asked for.
    synthetic: SyntheticStyle,
}

impl<'a> SizedFace<'a> {
    /// Parse `face` of `fonts` and give it a `size`, to be drawn in `style`.
    pub(super) fn new(
        fonts: &'a FontSet,
        face: &'a LoadedFace,
        size: GlyphSize,
        style: ShapeStyle,
    ) -> Result<Self, RenderError> {
        let ttf = face.ttf()?;
        let metrics = FontMetrics::from_face(&ttf);
        let advances = HintedAdvances::of(&ttf, &metrics, size);
        let height = |units: f32| size.y(advances.height(units as i32));
        let is_auto_hinted = !size.is_of_font() && is_hinted_by_code(&ttf) == Some(false);
        Ok(Self {
            id: face.id,
            face,
            auto_hinters: is_auto_hinted.then(|| fonts.auto_hinters()),
            shapers: face.shapers(fonts, &ttf),
            advances,
            size,
            synthetic: SyntheticStyle::missing(&ttf, style.weight, style.italic),
            ttf,
            em_size: (size.units().1 * advances.steps()) as f32 * metrics.units_per_em,
            ascent: height(metrics.ascender),
            descent: height(metrics.descender),
        })
    }

    /// Shape a `piece` of `text` and append its glyphs at `cursor`, advancing
    /// it. Clusters index the whole text. Font units point up and pixels
    /// down, so vertical offsets and advances change sign. In an `@` font the
    /// glyphs of characters from U+02F1 up are turned and advance by their
    /// vertical advance. A mark without an advance stays as far from the start
    /// of its letter as the font says, whatever the letter's advance is
    /// rounded to.
    pub(super) fn shape_run(
        &self,
        text: &str,
        piece: &TextPiece,
        with: &RunFeatures,
        glyphs: &mut Vec<ShapedGlyph>,
        cursor: &mut (f32, f32),
    ) {
        let (advances, size) = (self.advances, self.size);
        let cluster_offset = u32::try_from(piece.range.start).unwrap_or(u32::MAX);
        let units = self.harfbuzz_run(text, piece, with);
        let text = &text[piece.range.clone()];
        let rules = self.ttf.tables().gpos;
        let marks_first = piece.direction == Direction::RightToLeft;
        for letter in units.chunk_by(|one, next| one.1 == next.1) {
            let cluster = letter[0].1;
            let turned = with.vertical
                && text
                    .get(cluster as usize..)
                    .and_then(|rest| rest.chars().next())
                    .is_some_and(turns);
            let parts: Vec<_> = letter
                .iter()
                .map(|(id, _, position)| self.letter_glyph(GlyphId(*id as u16), *position, turned))
                .collect();
            let offsets = letter_offsets(&parts, marks_first, rules, advances);
            for ((glyph, offset), (.., [.., y_advance])) in parts.iter().zip(offsets).zip(letter) {
                let (x_offset, y_offset) = (size.x(offset.0), -size.y(offset.1));
                let x_advance = size.x(glyph.hinted);
                let y_advance = -size.y(advances.placed(*y_advance));
                glyphs.push(ShapedGlyph {
                    glyph_id: glyph.id.0.into(),
                    x_position: cursor.0 + x_offset,
                    y_position: cursor.1 + y_offset,
                    x_offset,
                    y_offset,
                    x_advance,
                    room: 0.0,
                    y_advance,
                    cluster: cluster.saturating_add(cluster_offset),
                    font_id: self.id,
                    font_size: self.em_size,
                    size,
                    ascent: self.ascent,
                    descent: self.descent,
                    turned,
                    synthetic: self.synthetic,
                    ink: glyph_ink(self, glyph.id, turned, self.synthetic),
                });
                cursor.0 += x_advance;
                cursor.1 += y_advance;
            }
        }
    }

    /// The glyph `id`, which the font has given a `position`: an offset and an
    /// advance.
    fn letter_glyph(&self, id: GlyphId, position: [i32; 4], turned: bool) -> LetterGlyph {
        let [x_offset, y_offset, x_advance, _] = position;
        let (auto_hinted, own, advance) = if turned {
            let advance = vertical_advance(&self.ttf, id) as i32;
            (None, advance, advance)
        } else {
            let own = self.ttf.glyph_hor_advance(id).map_or(0, i32::from);
            (self.auto_hinted_advance(id), own, x_advance)
        };
        LetterGlyph {
            id,
            offset: (x_offset, y_offset),
            advance,
            hinted: self.advances.hinted(auto_hinted, own, advance),
        }
    }

    /// The glyph `id` in place of `glyph`, with its own advance and ink.
    pub(super) fn measured(&self, id: GlyphId, glyph: &ShapedGlyph) -> ShapedGlyph {
        let own = self.ttf.glyph_hor_advance(id).map_or(0, i32::from);
        let part = self.letter_glyph(id, [0, 0, own, 0], glyph.turned);
        ShapedGlyph {
            glyph_id: id.0.into(),
            x_advance: self.size.x(part.hinted),
            ink: glyph_ink(self, id, glyph.turned, glyph.synthetic),
            ..glyph.clone()
        }
    }

    /// The advance of `glyph` in 64ths of a pixel at the shaping size, if the
    /// auto-hinter hints it.
    fn auto_hinted_advance(&self, glyph: GlyphId) -> Option<i64> {
        let factor = self.advances.factor();
        self.auto_hinters?
            .advance(self.face, &self.ttf, factor, glyph)
    }

    /// Glyphs, clusters and positions in font units of a `piece` of `text`,
    /// shaped by rustybuzz in its direction and script.
    fn harfbuzz_run(&self, text: &str, piece: &TextPiece, with: &RunFeatures) -> Vec<GlyphUnits> {
        let mut buffer = UnicodeBuffer::new();
        let [before, after] = match with.flow {
            Some(flow) => flow.around(text, &piece.range),
            None => joiners_around(text, &piece.range).map(String::from),
        };
        buffer.set_pre_context(&before);
        buffer.push_str(&text[piece.range.clone()]);
        buffer.set_post_context(&after);
        buffer.set_direction(piece.direction);
        if let Some(script) = piece.script {
            buffer.set_script(script);
        }
        if let Some(language) = run_language(with.language, piece.script) {
            buffer.set_language(language);
        }
        let output = rustybuzz::shape(self.shapers.of(piece.script), &with.features, buffer);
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
    use super::super::test_font::{build, build_with_boxes, build_with_forms, set_ascender, Name};
    use super::super::{GlyphSize, ShapeStyle, ShapedGlyph};
    use super::{RunFeatures, SizedFace, TextPiece};
    use crate::pipeline::font_set::FontSet;
    use rustybuzz::Direction;

    /// Family and PostScript names, which fontdb needs to load a face.
    const NAMES: &[Name<'_>] = &[(1, 0, 1, b"Legacy"), (1, 0, 6, b"Legacy")];

    /// `text` shaped at `size` from `font`, whose em is 1000 units.
    fn shape(
        font: Vec<u8>,
        text: &str,
        direction: Direction,
        size: impl Into<GlyphSize>,
    ) -> Vec<ShapedGlyph> {
        let mut db = fontdb::Database::new();
        db.load_font_data(font);
        let id = db.faces().next().expect("face").id;
        let fonts = FontSet::new(db);
        let loaded = LoadedFace::load(&fonts, id).expect("load");
        let face =
            SizedFace::new(&fonts, &loaded, size.into(), ShapeStyle::default()).expect("size");
        let (mut glyphs, mut cursor) = (Vec::new(), (5.0, 0.0));
        let with = RunFeatures {
            features: Vec::new(),
            vertical: false,
            language: None,
            flow: None,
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
    fn legacy(text: &str, direction: Direction) -> Vec<(u32, u32, f32, f32)> {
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
            legacy("麗Aש", Direction::LeftToRight),
            [
                (2, 7, 5.0, 77.0),
                (3, 10, 82.0, 102.0),
                (0, 11, 184.0, 26.0)
            ]
        );
    }

    /// One unit of the font is then a 64th of a pixel, widths are not rounded
    /// and lines have no height.
    #[test]
    fn a_size_of_zero_draws_fonts_in_their_own_units() {
        let font = build(4, &[(3, 1, &[(0x41, 2), (0x42, 3)])], NAMES);
        let size = GlyphSize::scaled(0.0, (200.0, 50.0));
        let glyphs = shape(font, "AB", Direction::LeftToRight, size);
        let advances: Vec<_> = glyphs.iter().map(|g| g.x_advance).collect();
        assert_eq!(advances, [300.0 * 2.0 / 64.0, 400.0 * 2.0 / 64.0]);
        assert_eq!((glyphs[0].ascent, glyphs[0].descent), (0.0, 0.0));
        assert_eq!(glyphs[0].font_size, 0.5 * 1000.0 / 64.0);
    }

    #[test]
    fn right_to_left_legacy_runs_are_reversed() {
        let glyphs = legacy("麗A", Direction::RightToLeft);
        assert_eq!(glyphs, [(3, 10, 5.0, 102.0), (2, 7, 107.0, 77.0)]);
    }

    #[test]
    fn marks_raised_in_font_units_go_up_on_screen() {
        let map = [(0xF14A, 1), (0xF1C4, 2)];
        let boxes = [[0; 4], [0, 0, 200, 400], [10, 0, 110, 50]];
        let font = build_with_boxes(3, &[(3, 0, &map)], NAMES, Some(178), &boxes);
        let glyphs = shape(font, "بَ", Direction::RightToLeft, 10.0);
        let fatha = &glyphs[0];
        assert_eq!(fatha.glyph_id, 2);
        let up = -(4.62_f32 * 64.0).round() / 64.0;
        assert_eq!((fatha.y_position, fatha.y_offset), (up, up));
    }

    /// The advances are what FreeType makes of the same font. Rounded, those
    /// of n and l would be 77 and 102.
    #[cfg(feature = "auto-hinting")]
    #[test]
    fn letters_without_hinting_code_are_auto_hinted() {
        let map: Vec<(u16, u16)> = "onlא7中".chars().map(|ch| ch as u16).zip(1..).collect();
        let boxes = [
            [0; 4],
            [51, -90, 171, 625],
            [19, 0, 251, 484],
            [36, -90, 199, 773],
            [38, 0, 239, 632],
            [37, -90, 479, 614],
            [50, 0, 313, 501],
        ];
        let font = build_with_boxes(7, &[(3, 1, &map)], NAMES, None, &boxes);
        let glyphs = shape(font, "onlא7中", Direction::LeftToRight, 256.0);
        let advances: Vec<_> = glyphs.iter().map(|g| g.x_advance).collect();
        assert_eq!(advances, [51.0, 76.0, 103.0, 128.0, 154.0, 179.0]);
    }

    /// The n is 24 pixels wide in FreeType. It would be 23 if the em were rounded
    /// to a whole 64th of a pixel, which it is 7553.7 of here.
    #[cfg(feature = "auto-hinting")]
    #[test]
    fn auto_hinted_letters_have_their_exact_size() {
        let map = [('n' as u16, 1), ('o' as u16, 2)];
        let boxes = [[0; 4], [32, 0, 134, 415], [27, 0, 128, 466]];
        let mut font = build_with_boxes(3, &[(3, 1, &map)], NAMES, None, &boxes);
        set_ascender(&mut font, 1969);
        let glyphs = shape(font, "no", Direction::LeftToRight, 256.0);
        let advances: Vec<_> = glyphs.iter().map(|g| g.x_advance).collect();
        assert_eq!(advances, [24.0, 35.0]);
    }

    #[test]
    fn a_font_that_the_auto_hinter_cannot_count_is_drawn_without_it() {
        let map = [(0x41, 1), (0x61, 2)];
        let forms = [(*b"smcp", 2, 3), (*b"c2sc", 1, 3)];
        let mut font = build_with_forms(&map, NAMES, &forms);
        let maxp = [0, 0, 0x50, 0, 0, 4];
        let at = font
            .windows(6)
            .position(|bytes| bytes == maxp)
            .expect("maxp");
        font[at..at + 3].copy_from_slice(&[0, 1, 0]);
        let glyphs = shape(font, "Aa", Direction::LeftToRight, 256.0);
        let advances: Vec<_> = glyphs.iter().map(|g| g.x_advance).collect();
        assert_eq!(advances, [51.0, 77.0]);
    }
}
