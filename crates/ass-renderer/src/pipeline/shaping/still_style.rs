//! A named style of a variable font as a font without styles, for `skrifa` to
//! hint. `skrifa` rounds the place of a style before it moves points by it.
//! Many places are halves or quarters, where points often end up in the middle
//! between two font units, and `FreeType` has them just beside it.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use read_fonts::tables::glyf::outline::{Outline, Unscaled};
use read_fonts::types::GlyphId;
use read_fonts::TableProvider;
use skrifa::font::Blob;
use skrifa::Tag;

use super::font_outline::load;
use super::resized_font::FontTables;
use super::shaping_fonts::StyledFont;

/// The tables of `font`, which has these ones, as a font without styles, or
/// `None` if it is in no named style, is no TrueType font or has a broken glyph.
pub(super) fn still(font: &StyledFont, tables: FontTables) -> Option<FontTables> {
    font.place.as_ref()?;
    font.rules.tables().glyf().ok()?;
    let count = u16::try_from(font.rules.num_glyphs()).ok()?;
    let mut glyphs = Glyphs::default();
    for glyph in 0..count {
        glyphs.add(&load(font, GlyphId::from(glyph), &Unscaled)?)?;
    }
    glyphs.places.extend(glyphs.end()?);
    let with = |tag: &[u8; 4], word: usize, value: u16| {
        let mut table = tables(Tag::new(tag))?.to_vec();
        let word = table.get_mut(2 * word..2 * word + 2)?;
        word.copy_from_slice(&value.to_be_bytes());
        Some((Tag::new(tag), Blob::from(table)))
    };
    let own = [
        with(b"head", LONG_PLACES, 1)?,
        with(b"hhea", WIDTH_COUNT, count)?,
        (Tag::new(b"hmtx"), Blob::from(glyphs.metrics)),
        (Tag::new(b"loca"), Blob::from(glyphs.places)),
        (Tag::new(b"glyf"), Blob::from(glyphs.outlines)),
    ];
    Some(Arc::new(move |tag| {
        let own = own.iter().find(|(other, _)| *other == tag);
        own.map_or_else(|| tables(tag), |(_, table)| Some(table.clone()))
    }))
}

/// The word in the table `head` that says whether the places of glyphs are long
/// ones.
const LONG_PLACES: usize = 25;
/// The word in the table `hhea` that says how many glyphs have a width.
const WIDTH_COUNT: usize = 17;

/// The tables `glyf`, `loca` and `hmtx`.
#[derive(Default)]
struct Glyphs {
    outlines: Vec<u8>,
    places: Vec<u8>,
    metrics: Vec<u8>,
}

impl Glyphs {
    fn end(&self) -> Option<[u8; 4]> {
        Some(u32::try_from(self.outlines.len()).ok()?.to_be_bytes())
    }

    /// Add the glyph with this `outline`, or return `None` if numbers of it are
    /// too large for the tables.
    fn add(&mut self, outline: &Outline<Unscaled>) -> Option<()> {
        self.places.extend(self.end()?);
        let columns: Vec<i32> = outline.points().iter().map(|point| point.x).collect();
        let rows: Vec<i32> = outline.points().iter().map(|point| point.y).collect();
        let [left, bottom] = [&columns, &rows].map(|at| at.iter().min().copied().unwrap_or(0));
        let [right, top] = [&columns, &rows].map(|at| at.iter().max().copied().unwrap_or(0));
        let width = u16::try_from(outline.adjusted_advance_width()).ok()?;
        self.metrics.extend(width.to_be_bytes());
        self.metrics.extend(i16::try_from(left).ok()?.to_be_bytes());
        if columns.is_empty() {
            return Some(());
        }
        let contours = i32::try_from(outline.contours().len()).ok()?;
        self.words([contours, left, bottom, right, top])?;
        for end in outline.contours() {
            self.outlines.extend(end.to_be_bytes());
        }
        self.words([0])?;
        let flags = outline.flags().iter().map(|flags| {
            let cubic = u8::from(flags.is_off_curve_cubic()) << 7;
            u8::from(flags.is_on_curve()) | cubic
        });
        self.outlines.extend(flags);
        for line in [columns, rows] {
            let before = core::iter::once(&0).chain(&line);
            self.words(line.iter().zip(before).map(|(to, from)| to - from))?;
        }
        Some(())
    }

    fn words(&mut self, words: impl IntoIterator<Item = i32>) -> Option<()> {
        for word in words {
            self.outlines
                .extend(i16::try_from(word).ok()?.to_be_bytes());
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use read_fonts::types::GlyphId;
    use read_fonts::FontRef;
    use skrifa::font::Font;
    use std::sync::Arc;

    use super::super::font_outline::contours;
    use super::super::shaping_fonts::StyledFont;
    use super::super::test_font::{
        build_with_boxes, build_with_points, fvar, make_composite, with_tables,
    };
    use super::super::test_variations::{gvar, Move};
    use super::{still, FontTables};

    /// The style at 0.3 of `font`, whose glyphs have these `moves`, and the same
    /// as a font without styles.
    fn styles(font: &[u8], moves: &[&[Move]]) -> [StyledFont; 2] {
        let fvar = fvar((*b"wght", [100, 400, 900]), &[(256, 550)]);
        let font = with_tables(font, &[(*b"fvar", fvar), gvar(moves)]);
        let tables: FontTables = {
            let font = font.clone();
            Arc::new(move |tag| {
                let table = FontRef::new(&font).expect("font").table_data(tag)?;
                Some(table.as_bytes().to_vec().into())
            })
        };
        let styled = StyledFont::read(font, 1 << 16).expect("font");
        let still = still(&styled, tables).expect("still font");
        let still = Font::new(still, 0).expect("font");
        [styled, StyledFont::new(still, 0)]
    }

    const WIDER: Move = ([0.0, 1.0, 1.0], 6, (1000, 0));

    /// The glyphs are a box, nothing, and a box beside that of the first one.
    #[test]
    fn glyphs_are_those_of_the_style() {
        let boxes = [[0, 0, 100, 500], [0; 4], [0, 0, 7, 7]];
        let mut font = build_with_boxes(3, &[], &[], None, &boxes);
        make_composite(&mut font, 0);
        let moves: [&[Move]; 3] = [&[WIDER], &[([0.0, 1.0, 1.0], 2, (1000, 0))], &[]];
        let [styled, still] = styles(&font, &moves);
        assert!(still.rules.normalized_coords().is_empty());
        for glyph in 0..3 {
            let of =
                |font: &StyledFont| contours(font, GlyphId::new(glyph), 1 << 16).expect("outline");
            assert_eq!(of(&still), of(&styled), "{glyph}");
        }
    }

    #[test]
    fn control_points_stay_what_they_are() {
        let points = [(0, 5, true), (0, 0, false), (5, 0, true), (11, 10, false)];
        let [styled, still] = styles(&build_with_points(&points), &[&[], &[]]);
        let of = |font: &StyledFont| contours(font, GlyphId::new(1), 1 << 16).expect("outline");
        assert_eq!(of(&still), of(&styled));
    }

    /// 1665 units are moved by 499.505 and not by 499.48.
    #[test]
    fn points_move_by_the_exact_place() {
        let font = build_with_boxes(1, &[], &[], None, &[[0, 0, 100, 500]]);
        let moves: [Move; 2] = [
            ([0.0, 1.0, 1.0], 6, (1665, 0)),
            ([0.0, 1.0, 1.0], 5, (-1665, 0)),
        ];
        let [_, still] = styles(&font, &[&moves]);
        let width = |font: &Font| {
            let metrics = font.glyph_metrics();
            metrics.scaled_f32(1000.0).h_advance(0u32.into())
        };
        assert_eq!(width(&still.rules), 600.0);
    }

    #[test]
    fn only_named_styles_become_still() {
        let font = build_with_boxes(1, &[], &[], None, &[[0, 0, 100, 500]]);
        let styled = StyledFont::read(font, 0).expect("font");
        assert!(still(&styled, Arc::new(|_| None)).is_none());
    }
}
