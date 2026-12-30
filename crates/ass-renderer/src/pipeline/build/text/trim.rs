//! Dropping the spaces at the ends of a line, as libass's `trim_whitespace`
//! does once an event is broken into lines.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use crate::pipeline::text_segmenter::TextSegment;

/// Whether `line` has something besides spaces on it.
pub(super) fn has_visible_text(line: &[TextSegment]) -> bool {
    line.iter().any(is_visible)
}

/// Drop the spaces at both ends of `line`, along with the segments that held
/// nothing else, so they add no width and their fonts no height. A line of
/// only spaces keeps them: it draws nothing but is as tall as their font.
pub(super) fn trim_spaces(line: &mut Vec<TextSegment>) {
    let Some(last) = line.iter().rposition(is_visible) else {
        return;
    };
    line.truncate(last + 1);
    let first = line.iter().position(is_visible).unwrap_or(last);
    let mut dropped = line.drain(..first).next_back();
    if let Some(segment) = line.first_mut().filter(|segment| !segment.is_drawing()) {
        let spaces = segment.text.len() - segment.text.trim_start_matches(' ').len();
        if spaces > 0 {
            segment.cut_start(spaces);
            dropped = Some(segment.clone());
        }
    }
    if let Some(dropped) = dropped {
        for segment in line.iter_mut().filter(|other| other.is_of_run(&dropped)) {
            segment.cut_start(0);
        }
    }
    if let Some(segment) = line.last_mut().filter(|segment| !segment.is_drawing()) {
        segment.cut_end(segment.text.trim_end_matches(' ').len());
    }
}

/// Whether `segment` draws something: a `\p` drawing, or text with more than
/// spaces in it.
fn is_visible(segment: &TextSegment) -> bool {
    segment.is_drawing() || segment.text.contains(|ch| ch != ' ')
}
