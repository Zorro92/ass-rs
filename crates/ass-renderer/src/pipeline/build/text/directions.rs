//! The reading direction of an event whose `Encoding` is -1, for which libass
//! works it out over all of the text instead of in each style run.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};

use core::mem;

use crate::pipeline::shaping::bidi::{ends_paragraph, visual_order};
use crate::pipeline::shaping::EventText;
use crate::pipeline::text_segmenter::TextSegment;

/// The `Encoding` that asks for this.
pub(super) const AUTOMATIC: i32 = -1;

/// What stands for a drawing in the text of its event.
const DRAWING: &str = "\u{FFFC}";

/// Cut the `runs` of an event where the direction of its text changes.
pub(super) fn cut_directions(runs: Vec<TextSegment>) -> Vec<TextSegment> {
    let text_of = |run: &TextSegment| {
        let text = if run.is_drawing() { DRAWING } else { &run.text };
        String::from(text)
    };
    let event = EventText::new(runs.iter().map(text_of).collect());
    let mut pieces = Vec::with_capacity(runs.len());
    let mut end = 0;
    for mut run in runs {
        let start = end;
        end += text_of(&run).len();
        for (range, flow) in event.pieces(start..end) {
            let rest = (range.end < end).then(|| run.split_off(range.len()));
            run.flow = Some(flow);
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

/// Put the pieces of `line` in the order they are drawn in, from left to right.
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
        let level = |piece: &TextSegment| piece.flow.as_ref().map_or(0, |flow| flow.level());
        let levels: Vec<u8> = paragraph.iter().map(level).collect();
        let mut pieces: Vec<Option<TextSegment>> = paragraph.into_iter().map(Some).collect();
        let order = visual_order(&levels).into_iter();
        line.extend(order.filter_map(|at| pieces[at].take()));
    }
}
