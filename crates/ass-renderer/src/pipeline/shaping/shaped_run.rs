//! The glyphs of a part of a run. As in libass, a run is shaped before it is
//! broken into lines: the letters at the end of a line keep the forms, the
//! widths and the direction that they have next to what follows them.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use core::ops::{Deref, Range};
use std::sync::Arc;

use smallvec::{smallvec, SmallVec};

use super::bidi::visual_runs;
use super::ink::ink_extents;
use super::{RunText, ShapedText};

/// A part of a run in one face.
pub(super) struct FaceHeight {
    /// Its bytes in the run.
    pub(super) range: Range<usize>,
    /// How far the face reaches above the baseline, in pixels.
    pub(super) ascent: f32,
    /// How far it reaches below, which is negative.
    pub(super) descent: f32,
}

/// A run that was shaped as a whole.
pub(crate) struct ShapedRun {
    pub(super) whole: ShapedText,
    pub(super) heights: Vec<FaceHeight>,
    /// Whether some of the text reads right to left, so that the order of its
    /// words depends on what is on the line with them.
    pub(super) is_mixed: bool,
}

/// A cached run, or just the glyphs needed for one line or drawing.
pub(crate) enum RunGlyphs {
    Whole(Arc<ShapedRun>),
    Owned(ShapedText),
}

impl Deref for RunGlyphs {
    type Target = ShapedText;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Whole(run) => &run.whole,
            Self::Owned(text) => text,
        }
    }
}

impl RunGlyphs {
    /// Take the glyphs out, copying only a shared run.
    pub(crate) fn into_owned(self) -> ShapedText {
        match self {
            Self::Whole(run) => run.whole.clone(),
            Self::Owned(text) => text,
        }
    }

    /// Keep the extra room before upright text local to this use of the run.
    pub(crate) fn with_room(self, letter: Option<usize>, spacing: f32) -> Self {
        let Some(letter) = letter else { return self };
        let mut text = self.into_owned();
        text.make_room_for_letter(letter, spacing);
        Self::Owned(text)
    }
}

impl ShapedRun {
    /// The memory that the run takes, in bytes.
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + size_of_val(self.whole.glyphs.as_slice())
            + size_of_val(self.heights.as_slice())
    }

    /// The glyphs of the part of the run that `text` asks for, in the order they
    /// have on a line of their own.
    pub(super) fn part(&self, text: &RunText<'_>) -> ShapedText {
        let part = &text.part;
        let ranges: SmallVec<[Range<usize>; 1]> = if self.is_mixed {
            let runs = visual_runs(text.whole, part.clone()).into_iter();
            runs.map(|run| run.range).collect()
        } else {
            smallvec![part.clone()]
        };
        let mut pen = (0.0, 0.0);
        let mut glyphs = Vec::with_capacity(part.len().min(self.whole.glyphs.len()));
        for range in ranges {
            for glyph in &self.whole.glyphs {
                let start = glyph.cluster as usize;
                if !range.contains(&start) {
                    continue;
                }
                let mut glyph = glyph.clone();
                glyph.cluster = u32::try_from(start - part.start).unwrap_or(u32::MAX);
                glyph.x_position = pen.0 + glyph.x_offset;
                glyph.y_position = pen.1 + glyph.y_offset;
                pen.0 += glyph.x_advance;
                pen.1 += glyph.y_advance;
                glyphs.push(glyph);
            }
        }
        let (ascent, descent) = self.height(part);
        let (ink_min, ink_max) = ink_extents(&glyphs).unwrap_or((0.0, pen.0));
        ShapedText {
            glyphs,
            width: pen.0,
            height: ascent - descent,
            baseline: ascent,
            font_size: self.whole.font_size,
            ascent,
            descent,
            ink_min,
            ink_max,
        }
    }

    /// The highest ascent and the lowest descent of the faces that the bytes
    /// `part` of the run are in.
    fn height(&self, part: &Range<usize>) -> (f32, f32) {
        let faces = self.heights.iter();
        faces
            .filter(|face| face.range.start < part.end && part.start < face.range.end)
            .map(|face| (face.ascent, face.descent))
            .reduce(|a, b| (a.0.max(b.0), a.1.min(b.1)))
            .unwrap_or((self.whole.ascent, self.whole.descent))
    }
}

#[cfg(test)]
mod tests {
    use core::ops::Range;

    use super::super::test_font::{build, build_with_forms, set_ascender, Name};
    use super::super::{shape_text_cached, shape_text_with_style, RunText, ShapeStyle, ShapedText};
    use crate::pipeline::font_set::FontSet;

    const NAMES: [Name<'_>; 2] = [(1, 0, 1, b"Main"), (1, 0, 6, b"Main")];

    fn font_set(files: impl IntoIterator<Item = Vec<u8>>) -> FontSet {
        let mut fonts = fontdb::Database::new();
        files
            .into_iter()
            .for_each(|file| fonts.load_font_data(file));
        FontSet::new(fonts)
    }

    /// The bytes `part` of `text`, which is the same from the cache.
    fn shape(text: &str, part: Range<usize>, fonts: &FontSet) -> ShapedText {
        let text = || RunText {
            part: part.clone(),
            ..text.into()
        };
        let style = ShapeStyle::default();
        let shaped = shape_text_with_style(text(), "Main", 40.0, style, fonts).expect("shape");
        for _ in 0..2 {
            let cached = shape_text_cached(text(), "Main", 40.0, style, fonts).expect("shape");
            assert_eq!(format!("{cached:?}"), format!("{shaped:?}"));
        }
        shaped
    }

    /// The characters of the bytes `part` of `text` in the order of their glyphs.
    fn order(text: &str, part: Range<usize>) -> String {
        let fonts = font_set([build(2, &[(3, 1, &[(0x41, 1)])], &NAMES)]);
        let line = &text[part.clone()];
        let glyphs = shape(text, part, &fonts).glyphs;
        let letters = glyphs.iter().map(|glyph| &line[glyph.cluster as usize..]);
        letters.filter_map(|rest| rest.chars().next()).collect()
    }

    #[test]
    fn a_part_keeps_the_directions_of_the_whole() {
        let text = "ab אב! גד cd";
        assert_eq!(order(text, 0..text.len()), "ab דג !בא cd");
        assert_eq!(order(text, 3..8), "!בא");
        assert_eq!(
            order(text, 3..9),
            "!בא ",
            "spaces go to the end of the line"
        );
        assert_eq!(order(text, 0..8), "ab !בא");
        assert_eq!(order(text, 9..text.len()), "דג cd");
        assert_eq!(order(text, 5..5), "");
        assert_eq!(order("ab\nאב! ג", 0..8), "ab\n!בא");
    }

    /// They are part of the newline before them, like marks after any other
    /// character, unless no letter says which script both are in.
    #[test]
    fn marks_after_a_newline_are_not_drawn() {
        assert_eq!(order("ab\n\u{301}cd", 3..7), "cd");
        assert_eq!(order("\n\u{36F}a", 1..4), "a");
        assert_eq!(order("\n\u{36F}", 1..3), "\u{36F}");
        assert_eq!(order("אב\n\u{301}cd", 5..9), "cd");
    }

    /// Glyph 1 is the letter alone, 2 at the end of a word, 3 at its start and 4
    /// inside.
    #[test]
    fn a_part_keeps_the_forms_and_places_of_its_letters() {
        let forms = [(*b"fina", 1, 2), (*b"init", 1, 3), (*b"medi", 1, 4)];
        let fonts = font_set([build_with_forms(&[(0x0628, 1)], &NAMES, &forms)]);
        let whole = shape("ببب", 0..6, &fonts);
        let part = shape("ببب", 2..6, &fonts);
        let ids = |shaped: &ShapedText| -> Vec<u32> {
            shaped.glyphs.iter().map(|glyph| glyph.glyph_id).collect()
        };
        assert_eq!((ids(&whole), ids(&part)), (vec![2, 4, 3], vec![2, 4]));
        assert_eq!(part.width, whole.glyphs[2].x_position);
        let last = shape("ببب", 0..2, &fonts);
        assert_eq!(
            (last.glyphs[0].x_position, last.glyphs[0].cluster),
            (0.0, 0)
        );
    }

    #[test]
    fn a_part_is_as_tall_as_its_own_faces() {
        let main = build(2, &[(3, 1, &[(0x41, 1)])], &NAMES);
        let names = [(1, 0, 1, &b"Other"[..]), (1, 0, 6, &b"Other"[..])];
        let mut other = build(2, &[(3, 1, &[(0x42, 1)])], &names);
        set_ascender(&mut other, 3000);
        let fonts = font_set([main, other]);
        let ascent = |part| shape("ABBA", part, &fonts).ascent;
        let (main, other) = (ascent(0..1), ascent(1..2));
        assert!(main < other, "{main} {other}");
        assert_eq!(
            [ascent(0..4), ascent(0..2), ascent(3..4)],
            [other, other, main]
        );
    }
}
