//! The characters of a text run and how much each covers, as libass has them
//! before it breaks an event into lines.

#[cfg(feature = "nostd")]
use alloc::{collections::BTreeMap, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{collections::BTreeMap, vec::Vec};

use super::run_font::RunFont;
use crate::pipeline::font_set::FontSet;
use crate::pipeline::shaping::ShapedGlyph;
use crate::pipeline::text_segmenter::TextSegment;
use crate::utils::RenderError;

/// A character of a run.
pub(super) struct Character {
    pub(super) ch: char,
    /// Where it starts in the text of the run.
    pub(super) start: usize,
    /// Left and right edge of its ink in pixels, from where it is.
    pub(super) ink: (f32, f32),
    /// The room its letter takes. A character that is part of the one before
    /// it, such as the end of a ligature, has ink but no room, unless it is the
    /// last one before upright text. The letter spacing comes on top.
    pub(super) advance: f32,
}

impl Character {
    /// Whether it covers anything from left to right.
    pub(super) fn has_ink(&self) -> bool {
        self.ink.0 < self.ink.1
    }
}

impl RunFont<'_> {
    /// The characters of the text run `run`, with the lines along them.
    pub(super) fn characters(
        &self,
        run: &TextSegment,
        fonts: &FontSet,
    ) -> Result<Vec<Character>, RenderError> {
        let shaped = self.shape_run(run, fonts)?;
        let letters: BTreeMap<usize, &[ShapedGlyph]> = shaped
            .glyphs
            .chunk_by(|a, b| a.cluster == b.cluster)
            .map(|glyphs| (glyphs[0].cluster as usize, glyphs))
            .collect();
        let mut last = None;
        let characters = run.text.char_indices().map(|(start, ch)| {
            let letter = letters.get(&start).copied().unwrap_or_default();
            last = letter.first().or(last);
            let ink = match (letter.first(), last) {
                (Some(glyph), _) => glyph.ink,
                (None, Some(whole)) => self.part(whole, ch, fonts)?.ink,
                (None, None) => None,
            };
            let ink = ink.unwrap_or_default();
            let advances = letter.iter().map(|glyph| glyph.x_advance + glyph.room);
            let advance = if letter.is_empty() && run.roomy_letter == Some(start) {
                (ink.1 - self.spacing).max(0.0)
            } else {
                advances.sum()
            };
            Ok(Character {
                ch,
                start,
                ink,
                advance,
            })
        });
        characters.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::RunFont;
    use crate::pipeline::font_set::FontSet;
    use crate::pipeline::shaping::test_font::build_with_boxes;
    use crate::pipeline::shaping::{GlyphSize, ShapeStyle};
    use crate::pipeline::tag_processor::TagContext;
    use crate::pipeline::text_segmenter::segment_text_with_tags;

    /// A letter with a mark on it, whose glyph has ink up to 25.6 pixels from
    /// where it starts.
    #[test]
    fn a_part_of_a_letter_gets_room_before_upright_text() {
        let map = [(0x628, 1), (0x64E, 2)];
        let boxes = [[0; 4], [0, 0, 200, 400], [0, 0, 100, 50]];
        let mut fonts = fontdb::Database::new();
        let names: [(_, _, _, &[u8]); 2] = [(1, 0, 1, b"Marks"), (1, 0, 6, b"Marks")];
        fonts.load_font_data(build_with_boxes(3, &[(3, 1, &map)], &names, None, &boxes));
        let fonts = FontSet::new(fonts);
        let segments = segment_text_with_tags("بَ", &TagContext::default(), false);
        let rooms = |roomy_letter, spacing| {
            let mut run = segments[0].clone();
            run.roomy_letter = roomy_letter;
            let font = RunFont {
                family: "Marks",
                size: GlyphSize::from(256.0),
                style: ShapeStyle::default(),
                spacing,
                scale: (1.0, 1.0),
            };
            let characters = font.characters(&run, &fonts).expect("characters");
            [0, 1].map(|index: usize| characters[index].advance)
        };
        let [letter, mark] = rooms(None, 0.0);
        assert_eq!(mark, 0.0);
        let ink = 1638.0 / 64.0;
        assert_eq!(rooms(Some(2), 0.0), [letter, ink]);
        assert_eq!(rooms(Some(2), 10.0), [letter, ink - 10.0]);
        assert_eq!(rooms(Some(2), 30.0), [letter, 0.0]);
    }
}
