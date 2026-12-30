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
    /// it, such as the end of a ligature, has ink but no room.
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
            Ok(Character {
                ch,
                start,
                ink: ink.unwrap_or_default(),
                advance: letter
                    .iter()
                    .map(|glyph| glyph.x_advance + glyph.room)
                    .sum(),
            })
        });
        characters.collect()
    }
}
