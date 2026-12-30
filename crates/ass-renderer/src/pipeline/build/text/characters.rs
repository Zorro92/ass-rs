//! The characters of a text run and how much each covers, as libass has them
//! before it breaks an event into lines.

#[cfg(feature = "nostd")]
use alloc::{collections::BTreeMap, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{collections::BTreeMap, vec::Vec};

use super::run_font::RunFont;
use super::types::TextDefaults;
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
        defaults: &TextDefaults,
        fonts: &FontSet,
    ) -> Result<Vec<Character>, RenderError> {
        let format = &run.tags.formatting;
        let is_lined = format.underline.unwrap_or(defaults.underline)
            || format.strikeout.unwrap_or(defaults.strikeout);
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
                (Some(glyph), _) => edges(glyph, is_lined),
                (None, Some(whole)) => edges(&self.part(whole, ch, fonts)?, is_lined),
                (None, None) => (0.0, 0.0),
            };
            Ok(Character {
                ch,
                start,
                ink,
                advance: letter
                    .iter()
                    .map(|glyph| glyph.x_advance + glyph.room)
                    .sum(),
            })
        });
        characters.collect()
    }
}

/// Left and right edge of `glyph`, with the line along it when it `is_lined`.
fn edges(glyph: &ShapedGlyph, is_lined: bool) -> (f32, f32) {
    let line = (is_lined && glyph.x_advance > 0.0).then_some((0.0, glyph.x_advance));
    let parts = glyph.ink.into_iter().chain(line);
    parts
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .unwrap_or_default()
}
