//! The place of each run in the text of its event, and the reading direction of an
//! event whose `Encoding` is -1, for which libass works it out over all of the
//! text instead of in each style run.

#[cfg(feature = "nostd")]
use alloc::{boxed::Box, vec::Vec};

use core::mem;
use core::ops::Range;

use smallvec::SmallVec;

use crate::pipeline::shaping::{EventText, ShapedText};
use crate::pipeline::text_segmenter::{FlowPiece, Segments, TextSegment};
use crate::pipeline::TextData;

/// The `Encoding` that asks for this.
pub(super) const AUTOMATIC: i32 = -1;

/// What stands for a drawing in the text of its event.
const DRAWING: &str = "\u{FFFC}";

/// The text that `run` is in its event.
pub(super) fn text_of(run: &TextSegment) -> &str {
    if run.is_drawing() {
        DRAWING
    } else {
        &run.text
    }
}

/// The bytes of `segment` in the text of its event.
pub(super) fn place_of(segment: &TextSegment) -> Option<Range<usize>> {
    let start = segment.piece.as_ref()?.start;
    let part = if segment.is_drawing() {
        0..DRAWING.len()
    } else {
        segment.text.range()
    };
    Some(start + part.start..start + part.end)
}

/// Tell the `runs` of an event their places in its text.
pub(super) fn place_runs(runs: &mut [TextSegment]) {
    if runs.len() < 2 {
        return;
    }
    let event = EventText::new(runs.iter().map(text_of).collect());
    let mut start = 0;
    for (number, run) in runs.iter_mut().enumerate() {
        run.piece = Some(FlowPiece {
            flow: event.run(start),
            run: number,
            start,
            starts_over: true,
        });
        start += text_of(run).len();
    }
}

/// Cut the `runs` of an event where the direction of its text changes.
pub(super) fn cut_directions(runs: Segments) -> Segments {
    let event = EventText::with_directions(runs.iter().map(text_of).collect());
    let mut pieces = Segments::with_capacity(runs.len());
    let mut end = 0;
    for (number, mut run) in runs.into_iter().enumerate() {
        let start = end;
        end += text_of(&run).len();
        for (range, flow) in event.pieces(start..end) {
            let rest = (range.end < end).then(|| run.split_off(range.len()));
            run.piece = Some(FlowPiece {
                flow,
                run: number,
                start: range.start,
                starts_over: false,
            });
            match rest {
                Some(rest) => pieces.push(mem::replace(&mut run, rest)),
                None => {
                    pieces.push(run);
                    break;
                }
            }
        }
    }
    pieces
}

/// How far the baseline has climbed on a line, over the runs and the pieces of
/// them that follow each other from left to right.
#[derive(Default)]
pub(super) struct Climb {
    pixels: f64,
}

impl Climb {
    /// Go back to the baseline of the line if `segment` starts there.
    pub(super) fn reach(&mut self, segment: &TextSegment) {
        let goes_on = |piece: &FlowPiece| !piece.starts_over;
        if !segment.piece.as_ref().is_some_and(goes_on) {
            self.pixels = 0.0;
        }
    }

    /// Move the `layer` of a segment to where the last one ends.
    pub(super) fn lift(&mut self, layer: &mut TextData, shaped: &ShapedText) {
        layer.view.pen.1 += self.pixels;
        self.pixels = shaped.climbed(self.pixels, layer.climb());
    }
}

/// The layers of a line's pieces in the order of the text, in which libass
/// draws them. The pieces of a style run are drawn as one.
pub(super) fn in_text_order(
    mut pieces: SmallVec<[(Option<FlowPiece>, Box<TextData>); 1]>,
) -> impl Iterator<Item = Box<TextData>> {
    pieces.sort_by_key(|(piece, layer)| {
        let piece = piece.as_ref();
        piece.map(|piece| piece.start + layer.text.range().start)
    });
    let mut last_run = None;
    pieces.into_iter().map(move |(piece, mut layer)| {
        let run = piece.map(|piece| piece.run);
        layer.goes_on = run.is_some() && run == last_run;
        last_run = run;
        layer
    })
}
