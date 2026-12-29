//! Finding the italic letters that upright text follows. As in libass's
//! `retrieve_glyphs`, such a letter takes as much room as it covers, so its
//! slant does not reach into the upright text.

use super::types::TextDefaults;
use crate::pipeline::text_segmenter::TextSegment;

/// Whether `text` has a letter in it, not only spaces and line breaks.
pub(super) fn has_letters(text: &str) -> bool {
    text.contains(|ch: char| !ch.is_whitespace())
}

/// Mark the runs of an event whose last letter is the last italic one before
/// upright text. Spaces and line breaks count as text of their run's style,
/// but it is the letter before them that needs the room.
pub(super) fn mark_italic_ends(runs: &mut [TextSegment], defaults: &TextDefaults) {
    let mut last_letters = None;
    for index in 0..runs.len() {
        let run = &runs[index];
        if run.tags.formatting.italic.unwrap_or(defaults.italic) {
            if has_letters(&run.text) {
                last_letters = Some(index);
            }
        } else if !run.text.is_empty() {
            if let Some(last) = last_letters.take() {
                runs[last].ends_italics = true;
            }
        }
    }
}
