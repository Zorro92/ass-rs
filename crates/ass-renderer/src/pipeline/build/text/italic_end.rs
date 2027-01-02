//! Finding the italic letters that upright text follows. As in libass's
//! `retrieve_glyphs`, such a letter takes as much room as it covers, so its
//! slant does not reach into the upright text.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use super::run_font::RunFont;
use super::types::TextDefaults;
use super::Scales;
use crate::pipeline::drawing::DrawingShape;
use crate::pipeline::text_segmenter::TextSegment;
use crate::utils::RenderError;

impl super::super::SoftwarePipeline {
    /// Mark the letters of an event's `runs` that need room where upright text
    /// follows italic text.
    pub(super) fn mark_italic_ends(
        &mut self,
        runs: &mut [TextSegment],
        defaults: &TextDefaults,
        scales: &Scales,
    ) -> Result<(), RenderError> {
        let is_italic = |run| is_italic(run, defaults);
        let follows_italics = |next: &usize| is_italic(&runs[next - 1]) && !is_italic(&runs[*next]);
        let starts: Vec<_> = (1..runs.len()).filter(follows_italics).collect();
        if !starts.is_empty() {
            self.add_faces(runs, defaults, scales)?;
        }
        for start in starts {
            let end = self.end_of_italics(&runs[..start], defaults, scales)?;
            if let Some((run, letter)) = end {
                runs[run].roomy_letter = Some(letter);
            }
        }
        Ok(())
    }

    /// The run and the place in it of the last character of `runs` that covers
    /// anything. Of the text before the italics at their end, libass only looks
    /// at the last character.
    fn end_of_italics(
        &mut self,
        runs: &[TextSegment],
        defaults: &TextDefaults,
        scales: &Scales,
    ) -> Result<Option<(usize, usize)>, RenderError> {
        for (index, run) in runs.iter().enumerate().rev() {
            let letter = if !is_italic(run, defaults) {
                let last = run.text.char_indices().next_back();
                last.map(|(start, _)| if run.is_drawing() { 0 } else { start })
            } else if run.is_drawing() {
                let shape = self.drawing_shape(run, defaults.scale(), scales);
                let ink = shape.as_ref().map(DrawingShape::ink);
                ink.filter(|ink| ink.0 < ink.1).map(|_| 0)
            } else {
                let font = RunFont::resolve(&run.tags, defaults, scales);
                let mut last = None;
                font.for_each_character(run, &self.fonts, |character| {
                    if character.has_ink() {
                        last = Some(character.start);
                    }
                })?;
                last
            };
            if letter.is_some() {
                return Ok(letter.map(|letter| (index, letter)));
            }
        }
        Ok(None)
    }
}

fn is_italic(run: &TextSegment, defaults: &TextDefaults) -> bool {
    run.tags.formatting.italic.unwrap_or(defaults.italic)
}
