//! The place of each run in the text of its event, and the reading direction of an
//! event whose `Encoding` is -1, for which libass works it out over all of the
//! text instead of in each style run.

#[cfg(feature = "nostd")]
use alloc::{boxed::Box, string::String, vec::Vec};

use core::mem;

use crate::pipeline::shaping::bidi::{ends_paragraph, visual_order};
use crate::pipeline::shaping::{EventText, ShapedText};
use crate::pipeline::text_segmenter::{FlowPiece, TextSegment};
use crate::pipeline::TextData;

/// The `Encoding` that asks for this.
pub(super) const AUTOMATIC: i32 = -1;

/// What stands for a drawing in the text of its event.
const DRAWING: &str = "\u{FFFC}";

/// The text that `run` is in its event.
fn text_of(run: &TextSegment) -> &str {
    if run.is_drawing() {
        DRAWING
    } else {
        &run.text
    }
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
            number,
        });
        start += text_of(run).len();
    }
}

/// Cut the `runs` of an event where the direction of its text changes.
pub(super) fn cut_directions(runs: Vec<TextSegment>) -> Vec<TextSegment> {
    let event = EventText::with_directions(runs.iter().map(text_of).collect());
    let mut pieces = Vec::with_capacity(runs.len());
    let mut end = 0;
    for (number, mut run) in runs.into_iter().enumerate() {
        let start = end;
        end += text_of(&run).len();
        for (range, flow) in event.pieces(start..end) {
            let rest = (range.end < end).then(|| run.split_off(range.len()));
            run.piece = Some(FlowPiece {
                flow,
                run: number,
                number: pieces.len(),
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

/// Put the pieces of `line` in the order they have on it, from left to right.
pub(super) fn order_line(line: &mut Vec<TextSegment>) {
    let mut paragraphs: Vec<Vec<TextSegment>> = Vec::new();
    let mut is_new = true;
    for piece in mem::take(line) {
        let ends = !piece.is_drawing() && piece.text.ends_with(ends_paragraph);
        match paragraphs.last_mut().filter(|_| !is_new) {
            Some(paragraph) => paragraph.push(piece),
            None => paragraphs.push([piece].into()),
        }
        is_new = ends;
    }
    for paragraph in paragraphs {
        let level =
            |piece: &TextSegment| piece.piece.as_ref().map_or(0, |piece| piece.flow.level());
        let levels: Vec<u8> = paragraph.iter().map(level).collect();
        let mut pieces: Vec<Option<TextSegment>> = paragraph.into_iter().map(Some).collect();
        let order = visual_order(&levels).into_iter();
        line.extend(order.filter_map(|at| pieces[at].take()));
    }
}

/// How far the baseline of a style run has climbed over the pieces of it that
/// follow each other on a line.
#[derive(Default)]
pub(super) struct Climb {
    run: Option<usize>,
    pixels: f64,
}

impl Climb {
    /// Move the `layer` of the next `piece` to where the last one ends. Every
    /// run starts on the baseline of the line.
    pub(super) fn lift(&mut self, piece: &FlowPiece, layer: &mut TextData, shaped: &ShapedText) {
        if self.run.replace(piece.run) != Some(piece.run) {
            self.pixels = 0.0;
        }
        layer.view.pen.1 += self.pixels;
        self.pixels = shaped.climbed(self.pixels, layer.climb());
    }
}

/// The layers of a line's pieces in the order of the text, in which libass
/// draws them. The pieces of a style run are drawn as one.
pub(super) fn in_text_order(
    mut pieces: Vec<(Option<FlowPiece>, Box<TextData>)>,
) -> impl Iterator<Item = Box<TextData>> {
    pieces.sort_by_key(|(piece, _)| piece.as_ref().map(|piece| piece.number));
    let mut last_run = None;
    pieces.into_iter().map(move |(piece, mut layer)| {
        let run = piece.map(|piece| piece.run);
        layer.goes_on = run.is_some() && run == last_run;
        last_run = run;
        layer
    })
}
