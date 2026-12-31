//! A face scaled to an ASS font size, and shaping one run with it.

#[cfg(feature = "nostd")]
use alloc::{format, string::String, sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use core::ops::Range;

use crate::pipeline::font_set::FontSet;
use crate::utils::RenderError;
use fontdb::ID as FontId;
use harfrust::{Buffer, Direction, Feature, Script, ShapeOptions, ShaperFont};
use read_fonts::types::GlyphId;

use super::faces::LoadedFace;
use super::font_outline::contours;
use super::font_queries::FontQueries;
use super::glyph_outline::OutlinePoint;
use super::hinted_advance::{is_hinted_by_code, HintedAdvances};
use super::hinter::{HintedGlyph, Hinters};
use super::ink::glyph_ink;
use super::joiners::joiners_around;
use super::script_language::run_language;
use super::shaping_fonts::StyledFont;
use super::text_flow::PieceFlow;
use super::turned_glyphs::Turns;
use super::vertical::{turns, vertical_advance};
use super::{FontMetrics, GlyphSize, ShapeStyle, ShapedGlyph, SyntheticStyle, TextLines};

/// What the runs of a text are shaped with, whichever face they use.
pub(super) struct RunFeatures<'a> {
    /// The font features to turn on or off.
    pub(super) features: Vec<Feature>,
    /// Which glyphs of the font are turned, if it is an `@` font.
    pub(super) turns: Option<Arc<Turns>>,
    /// The language that the script's header names.
    pub(super) language: Option<[u8; 2]>,
    /// The place of the text, if it is a piece of a longer one.
    pub(super) piece: Option<&'a PieceFlow>,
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
    /// What hints the glyphs of the face, unless they are in font units.
    hinters: Option<&'a Hinters>,
    /// Whether that moves the edges of its glyphs sideways, too.
    is_auto_hinted: bool,
    /// The rules of the face.
    pub(super) font: Arc<StyledFont>,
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
    /// The lines along the text.
    pub(super) lines: TextLines,
}

impl<'a> SizedFace<'a> {
    /// Parse `face` of `fonts` and give it a `size`, to be drawn in `style`.
    pub(super) fn new(
        fonts: &'a FontSet,
        face: &'a LoadedFace,
        size: GlyphSize,
        style: ShapeStyle,
    ) -> Result<Self, RenderError> {
        let font = face.shaping_font(fonts)?;
        let metrics = FontMetrics::of(&font);
        let advances = HintedAdvances::of(&font, &metrics, size);
        let height = |units: f32| size.y(advances.height(units as i32));
        Ok(Self {
            id: face.id,
            face,
            hinters: (!size.is_of_font()).then(|| fonts.hinters()),
            is_auto_hinted: is_hinted_by_code(&font) == Some(false),
            advances,
            size,
            synthetic: SyntheticStyle::missing(&font.rules.tables(), style.weight, style.italic),
            lines: style.lines,
            font,
            em_size: (size.units().1 * advances.steps()) as f32 * metrics.units_per_em,
            ascent: height(metrics.ascender),
            descent: height(metrics.descender),
        })
    }

    /// Append the glyphs of a `piece` of `text` as they were `shaped`, at `cursor`,
    /// advancing it. Clusters index the whole text. Fonts count up and pixels down,
    /// so vertical offsets and advances change sign. In an `@` font (`vertical`) the
    /// glyphs of characters from U+02F1 up are turned.
    pub(super) fn place(
        &self,
        text: &str,
        piece: &TextPiece,
        shaped: &Buffer,
        vertical: bool,
        glyphs: &mut Vec<ShapedGlyph>,
        cursor: &mut (f32, f32),
    ) {
        let size = self.size;
        let text = &text[piece.range.clone()];
        for (info, at) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            let start = info.cluster as usize;
            let letter = text.get(start..).and_then(|rest| rest.chars().next());
            let turned = vertical && letter.is_some_and(turns);
            let id = GlyphId::new(info.glyph_id);
            let (x_offset, y_offset) = (size.x(at.x_offset.into()), -size.y(at.y_offset.into()));
            let (x_advance, y_advance) =
                (size.x(at.x_advance.into()), -size.y(at.y_advance.into()));
            glyphs.push(ShapedGlyph {
                glyph_id: id.to_u32(),
                x_position: cursor.0 + x_offset,
                y_position: cursor.1 + y_offset,
                x_offset,
                y_offset,
                x_advance,
                room: 0.0,
                y_advance,
                cluster: u32::try_from(piece.range.start + start).unwrap_or(u32::MAX),
                font_id: self.id,
                font_size: self.em_size,
                size,
                ascent: self.ascent,
                descent: self.descent,
                turned,
                synthetic: self.synthetic,
                ink: glyph_ink(self, id, turned, self.synthetic),
            });
            cursor.0 += x_advance;
            cursor.1 += y_advance;
        }
    }

    /// The glyph `id` in place of `glyph`, with its own advance and ink.
    pub(super) fn measured(&self, id: GlyphId, glyph: &ShapedGlyph) -> ShapedGlyph {
        ShapedGlyph {
            glyph_id: id.to_u32(),
            x_advance: self.size.x(self.advance(id, glyph.turned)),
            ink: glyph_ink(self, id, glyph.turned, glyph.synthetic),
            ..glyph.clone()
        }
    }

    /// The advance of `glyph` in 64ths of a pixel at the shaping size. If it is
    /// `turned`, that is how high it is.
    pub(super) fn advance(&self, glyph: GlyphId, turned: bool) -> i64 {
        if turned {
            let own = vertical_advance(&self.font, glyph);
            let scale = self.is_auto_hinted.then(|| self.height_scale(glyph));
            return self.advances.whole_height(own, scale.flatten());
        }
        let hinted = self.is_auto_hinted.then(|| self.hinted(glyph)).flatten();
        hinted
            .and_then(|glyph| glyph.advance)
            .unwrap_or_else(|| self.advances.whole(self.font.width(glyph)))
    }

    /// `glyph` after hinting it.
    fn hinted(&self, glyph: GlyphId) -> Option<HintedGlyph> {
        self.hinters?
            .hinted(self.face, &self.font, self.advances, glyph)
    }

    /// What the auto-hinter scales the height of `glyph` by.
    fn height_scale(&self, glyph: GlyphId) -> Option<i64> {
        self.hinters?
            .height_scale(self.face, &self.font, self.advances, glyph)
    }

    /// The pixels that `glyph` lies in at the shaping size: the left, bottom,
    /// right and top edge in 64ths.
    pub(super) fn covered(&self, glyph: GlyphId) -> [i64; 4] {
        if let Some(hinted) = self.hinted(glyph) {
            return hinted.covered;
        }
        let contours = contours(&self.font, glyph, self.advances.factor()).unwrap_or_default();
        let edges = |place: fn(&OutlinePoint) -> i32| {
            let places = || contours.iter().flatten().map(place);
            let (low, high) = (places().min(), places().max());
            let edges = (low.unwrap_or(0).into(), high.unwrap_or(0).into());
            self.advances.covered(edges)
        };
        let ([left, right], [bottom, top]) = (edges(|point| point.x), edges(|point| point.y));
        [left, bottom, right, top]
    }

    /// The glyphs that HarfBuzz makes of a `piece` of `text` and where it puts
    /// them, in 64ths of a pixel at the shaping size.
    pub(super) fn shape(
        &self,
        text: &str,
        piece: &TextPiece,
        with: &RunFeatures,
    ) -> Result<Buffer, RenderError> {
        let mut buffer = Buffer::new();
        let [before, after] = match with.piece {
            Some(place) => place.around(text, &piece.range),
            None => joiners_around(text, &piece.range).map(String::from),
        };
        buffer.set_pre_context(&before);
        buffer.push_str(&text[piece.range.clone()]);
        buffer.set_post_context(&after);
        buffer.set_direction(piece.direction);
        buffer.set_script(piece.script);
        buffer.set_language(run_language(with.language, piece.script));
        let queries = FontQueries::new(self, with.turns.as_deref());
        let em = i32::try_from(self.advances.em()).unwrap_or(i32::MAX);
        let font = ShaperFont::new(&self.font.rules)
            .with_scale(em)
            .with_font_funcs(Some(&queries));
        let options = ShapeOptions::new().features(&with.features);
        harfrust::shape(&font, &mut buffer, options)
            .map_err(|e| RenderError::FontError(format!("Failed to shape text: {e}")))?;
        Ok(buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::super::faces::LoadedFace;
    #[cfg(feature = "hinting")]
    use super::super::instances::add_instances;
    use super::super::test_font::{build, build_with_boxes, build_with_forms, Name};
    #[cfg(feature = "hinting")]
    use super::super::test_font::{fvar, with_tables};
    #[cfg(feature = "hinting")]
    use super::super::test_variations::{gvar, Move};
    use super::super::{GlyphSize, ShapeStyle, ShapedGlyph};
    use super::{RunFeatures, SizedFace, TextPiece};
    use crate::pipeline::font_set::FontSet;
    use harfrust::{Direction, Script};
    #[cfg(feature = "hinting")]
    use read_fonts::types::GlyphId;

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
            turns: None,
            language: None,
            piece: None,
        };
        let piece = TextPiece {
            range: 7..7 + text.len(),
            direction,
            script: (direction == Direction::RightToLeft).then_some(Script::ARABIC),
        };
        let text = format!("1234567{text}");
        let shaped = face.shape(&text, &piece, &with).expect("shape");
        face.place(&text, &piece, &shaped, false, &mut glyphs, &mut cursor);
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
        let size = GlyphSize::scaled(0.0, (2.0, 0.5));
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
        let up = -(118.875_f32 * 10.0 / 256.0 * 64.0).round() / 64.0;
        assert_eq!((fatha.y_position, fatha.y_offset), (up, up));
    }

    /// The advances are what FreeType makes of the same font. Rounded, those
    /// of n and l would be 77 and 102.
    #[cfg(feature = "hinting")]
    #[test]
    fn letters_without_hinting_code_are_auto_hinted() {
        let map: Vec<(u16, u16)> = "onlא7中".chars().map(|ch| ch as u16).zip(1..).collect();
        let boxes = [
            [0; 4],
            [0, -90, 120, 625],
            [0, 0, 232, 484],
            [0, -90, 163, 773],
            [0, 0, 201, 632],
            [0, -90, 442, 614],
            [0, 0, 263, 501],
        ];
        let font = build_with_boxes(7, &[(3, 1, &map)], NAMES, None, &boxes);
        let glyphs = shape(font, "onlא7中", Direction::LeftToRight, 256.0);
        let advances: Vec<_> = glyphs.iter().map(|g| g.x_advance).collect();
        assert_eq!(advances, [51.0, 76.0, 103.0, 128.0, 154.0, 179.0]);
    }

    /// The n is 24 pixels wide in FreeType. It would be 23 if the em were rounded
    /// to a whole 64th of a pixel, which it is 7553.7 of here.
    #[cfg(feature = "hinting")]
    #[test]
    fn auto_hinted_letters_have_their_exact_size() {
        let map = [('n' as u16, 1), ('o' as u16, 2)];
        let boxes = [[0; 4], [32, 0, 134, 415], [27, 0, 128, 466]];
        let mut font = build_with_boxes(3, &[(3, 1, &map)], NAMES, None, &boxes);
        super::super::test_font::set_ascender(&mut font, 1969);
        let glyphs = shape(font, "no", Direction::LeftToRight, 256.0);
        let advances: Vec<_> = glyphs.iter().map(|g| g.x_advance).collect();
        assert_eq!(advances, [24.0, 35.0]);
    }

    /// The n of the style is 10.5001 units wider than that of the font, so 11.
    /// It is 54 pixels wide in FreeType, and would be 53 with 10 units.
    #[cfg(feature = "hinting")]
    #[test]
    fn letters_of_named_styles_are_hinted_at_their_exact_place() {
        let map = [('n' as u16, 1), ('o' as u16, 2)];
        let boxes = [[0; 4], [32, 0, 134, 415], [27, 0, 128, 466]];
        let names = [NAMES, &[(1, 0, 256, b"Style")]].concat();
        let font = build_with_boxes(3, &[(3, 1, &map)], &names, None, &boxes);
        let fvar = fvar((*b"wght", [100, 400, 900]), &[(256, 550)]);
        let wider: [Move; 2] = [
            ([0.0, 1.0, 1.0], 6, (35, 0)),
            ([0.0, 1.0, 1.0], 5, (-35, 0)),
        ];
        let font = with_tables(&font, &[(*b"fvar", fvar), gvar(&[&[], &wider, &[]])]);
        let mut db = fontdb::Database::new();
        db.load_font_data(font);
        add_instances(&mut db);
        let style = db.faces().find(|face| face.index > 0).expect("style").id;
        let fonts = FontSet::new(db);
        let loaded = LoadedFace::load(&fonts, style).expect("load");
        let size = GlyphSize::from(256.0);
        let face = SizedFace::new(&fonts, &loaded, size, ShapeStyle::default()).expect("size");
        assert_eq!(face.advance(GlyphId::new(1), false), 54 * 64);
    }

    /// The letters are 129.5 pixels high, which the auto-hinter makes 130. The
    /// line of 256 pixels becomes 257 high along with them, as in FreeType.
    #[cfg(feature = "hinting")]
    #[test]
    fn auto_hinted_letters_are_as_high_as_the_small_ones_make_them() {
        let letters = "хпншезос中".chars().map(|ch| ch as u16);
        let map: Vec<(u16, u16)> = letters.zip(1..).collect();
        let mut boxes = [[20, 0, 120, 506]; 10];
        boxes[0] = [0; 4];
        let mut db = fontdb::Database::new();
        db.load_font_data(build_with_boxes(10, &[(3, 1, &map)], NAMES, None, &boxes));
        let id = db.faces().next().expect("face").id;
        let fonts = FontSet::new(db);
        let loaded = LoadedFace::load(&fonts, id).expect("load");
        let size = GlyphSize::from(256.0);
        let face = SizedFace::new(&fonts, &loaded, size, ShapeStyle::default()).expect("size");
        let heights = [1, 8, 9].map(|glyph| face.advance(GlyphId::new(glyph), true));
        assert_eq!(heights, [257 * 64, 257 * 64, 256 * 64]);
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
