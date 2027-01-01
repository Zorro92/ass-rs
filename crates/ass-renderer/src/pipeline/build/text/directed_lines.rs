//! The order of the text on the lines of an event whose direction is worked out over
//! all of it.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec, vec::Vec};

use core::mem;
use core::ops::Range;

use super::colors::line_ends;
use super::directions::{place_of, text_of};
use super::trim::has_visible_text;
use crate::pipeline::shaping::bidi::{visual_lines, DirectionalRun};
use crate::pipeline::text_segmenter::{Segments, TextSegment};

/// The lines of an event whose direction is worked out over all of its text.
pub(super) struct DirectedLines {
    text: String,
    /// The bytes of each line in the text.
    lines: Vec<Range<usize>>,
    /// The runs of one direction on each line, from left to right.
    runs: Vec<Vec<DirectionalRun>>,
    /// Where the style runs start in the text, if any of them is sheared.
    sheared: Option<Vec<usize>>,
}

impl DirectedLines {
    /// The lines that the `pieces` of an event are broken into.
    pub(super) fn new(pieces: &[TextSegment]) -> Self {
        let text: String = pieces.iter().map(text_of).collect();
        let mut starts = vec![0];
        let mut style_runs = Vec::new();
        let mut last_run = None;
        for piece in pieces {
            let Some((place, flow)) = place_of(piece).zip(piece.piece.as_ref()) else {
                continue;
            };
            let ends = line_ends(piece).into_iter();
            starts.extend(ends.map(|(at, newline)| place.start + at + usize::from(newline)));
            if last_run.replace(flow.run) != Some(flow.run) {
                style_runs.push(place.start);
            }
        }
        let ends = starts.iter().skip(1).copied().chain([text.len()]);
        let lines: Vec<_> = starts.iter().zip(ends).map(|(&a, b)| a..b).collect();
        let is_sheared = |piece: &TextSegment| piece.tags.shear_y.is_some_and(|y| y != 0.0);
        Self {
            runs: visual_lines(&text, &lines),
            text,
            lines,
            sheared: pieces.iter().any(is_sheared).then_some(style_runs),
        }
    }

    /// Put the pieces of the line `number`, without the spaces around it, in the
    /// order that they have on it from left to right.
    pub(super) fn order(&self, number: usize, line: &mut Segments) {
        if !has_visible_text(line) {
            return;
        }
        let pieces = mem::take(line);
        let restarts = self.restarts(number, &pieces);
        let mut slot = 0;
        let mut starts_over = false;
        for run in &self.runs[number] {
            let (parts, end) = self.cut(run, slot, &restarts);
            slot = end;
            for (part, is_restart) in parts {
                starts_over |= is_restart;
                let start = line.len();
                line.extend(pieces.iter().filter_map(|piece| within(piece, &part)));
                if run.rtl {
                    line[start..].reverse();
                }
                if let Some(piece) = line.get_mut(start).and_then(|first| first.piece.as_mut()) {
                    piece.starts_over = mem::take(&mut starts_over);
                }
            }
        }
    }

    /// The places from the left of a line, counted in characters, at which the
    /// baseline of sheared text starts over. As in libass
    /// (`apply_baseline_shear`), those are the numbers that the first character
    /// of a style run and the first one that is not a space have in the text of
    /// the line, even where that reads from right to left.
    fn restarts(&self, number: usize, pieces: &[TextSegment]) -> Vec<usize> {
        let Some(style_runs) = &self.sheared else {
            return Vec::new();
        };
        let line = &self.lines[number];
        let visible = pieces.first().and_then(place_of).map(|place| place.start);
        let starts = style_runs.iter().copied().chain(visible);
        let starts = [line.start].into_iter().chain(starts);
        let on_line = starts.filter(|start| line.contains(start));
        on_line
            .map(|start| self.text[line.start..start].chars().count())
            .collect()
    }

    /// Cut a `run` at the `restarts` of the baseline: the parts from left to right,
    /// whether the baseline starts over with them, and the place on the line after
    /// the run, which starts at `slot`.
    fn cut(
        &self,
        run: &DirectionalRun,
        slot: usize,
        restarts: &[usize],
    ) -> (Vec<(Range<usize>, bool)>, usize) {
        let text = &self.text[run.range.clone()];
        let mut starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        starts.push(text.len());
        let count = starts.len() - 1;
        let mut cuts: Vec<usize> = restarts
            .iter()
            .filter_map(|at| at.checked_sub(slot))
            .filter(|&at| 0 < at && at < count)
            .chain([0, count])
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        let parts = cuts.windows(2).map(|cut| {
            let (from, to) = if run.rtl {
                (count - cut[1], count - cut[0])
            } else {
                (cut[0], cut[1])
            };
            let bytes = run.range.start + starts[from]..run.range.start + starts[to];
            (bytes, restarts.contains(&(slot + cut[0])))
        });
        (parts.collect(), slot + count)
    }
}

/// What the bytes `part` of an event's text have of `piece`.
fn within(piece: &TextSegment, part: &Range<usize>) -> Option<TextSegment> {
    let place = place_of(piece)?;
    let start = place.start.max(part.start);
    let end = place.end.min(part.end);
    if start >= end {
        None
    } else if piece.is_drawing() {
        Some(piece.clone())
    } else {
        Some(piece.part(start - place.start..end - place.start))
    }
}
