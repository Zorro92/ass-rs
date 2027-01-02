//! Text segmentation for handling inline formatting changes

use core::mem;
use core::ops::{Range, RangeInclusive};

#[cfg(feature = "nostd")]
use alloc::{string::String, sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::String, sync::Arc, vec::Vec};

use smallvec::SmallVec;

use super::shaping::TextFlow;
use super::tag_processor::{Fade, ProcessedTags, TagContext, TagReader};
use super::TextPart;

/// The place of a run in the text of its event, or that of a piece of a run where
/// the text is cut where its direction changes.
#[derive(Debug, Clone)]
pub struct FlowPiece {
    /// What the text around it says about it.
    pub flow: TextFlow,
    /// The number of the style run that it is or belongs to.
    pub run: usize,
    /// Where the text that it was cut out of starts in the event's text.
    pub start: usize,
    /// Whether the baseline of a sheared run starts over here.
    pub starts_over: bool,
}

/// A text segment with its own formatting
#[derive(Debug, Clone)]
pub struct TextSegment {
    /// The plain text content
    pub text: TextPart,
    /// Starting position in original text
    pub start: usize,
    /// Ending position in original text  
    pub end: usize,
    /// Active tags for this segment
    pub tags: Arc<ProcessedTags>,
    /// Where the letter is in `text` that takes as much room as it covers,
    /// because upright text follows its slant.
    pub roomy_letter: Option<usize>,
    /// Where in `text` a fade starts. As in libass, the text on the same line
    /// still looks like the start of the segment.
    pub later_fade: Option<(usize, Fade)>,
    /// Where in `text` lines start that would not fit on the one before.
    pub breaks: Vec<usize>,
    /// The place of `text` in the event's text, if there is more than this run.
    pub piece: Option<FlowPiece>,
}

/// The segments of an event or of one of its lines, most often a single one.
pub(crate) type Segments = SmallVec<[TextSegment; 1]>;

impl TextSegment {
    /// The `text` at the bytes `place` of the event's, all of it with `tags`.
    fn new(text: TextPart, place: Range<usize>, tags: Arc<ProcessedTags>) -> Self {
        Self {
            text,
            start: place.start,
            end: place.end,
            tags,
            roomy_letter: None,
            later_fade: None,
            breaks: Vec::new(),
            piece: None,
        }
    }

    /// The tags, to change those of this segment alone.
    pub(crate) fn tags_mut(&mut self) -> &mut ProcessedTags {
        Arc::make_mut(&mut self.tags)
    }

    /// Whether the text is a `\p` drawing.
    pub(crate) fn is_drawing(&self) -> bool {
        self.tags.drawing_mode.is_some_and(|level| level > 0)
    }

    /// Drop the first `len` bytes of the text. As in libass, the rest is a run
    /// of its own, which a fade includes that started in the part dropped.
    pub(crate) fn cut_start(&mut self, len: usize) {
        self.drop_start(len);
        if let Some((at, fade)) = self.later_fade.take() {
            if at <= len {
                self.tags_mut().fade = Some(fade);
            } else {
                self.later_fade = Some((at - len, fade));
            }
        }
    }

    fn drop_start(&mut self, len: usize) {
        self.text.cut_start(len);
        self.roomy_letter = self.roomy_letter.and_then(|at| at.checked_sub(len));
    }

    /// Drop the text from the byte `at` on.
    pub(crate) fn cut_end(&mut self, at: usize) {
        self.text.cut_end(at);
        self.roomy_letter = self.roomy_letter.filter(|&letter| letter < at);
    }

    /// The bytes `range` of the text, which look the same and are shaped as before.
    pub(crate) fn part(&self, range: Range<usize>) -> Self {
        let mut part = self.clone();
        part.cut_end(range.end);
        part.drop_start(range.start);
        part
    }

    /// Whether this is a piece of the same style run as `other`, cut out where
    /// the direction of its text changes.
    pub(crate) fn is_of_run(&self, other: &Self) -> bool {
        let run = |segment: &Self| segment.piece.as_ref().map(|piece| piece.run);
        self.piece.is_some() && run(self) == run(other)
    }

    /// Cut the run in two at the byte `at` of its text and return the second
    /// part, which goes on with what the first one is at on its last line. Each
    /// is shaped on its own.
    pub(crate) fn split_off(&mut self, at: usize) -> Self {
        let mut rest = self.clone();
        let line_start = self.text[..at].rfind('\n').map_or(0, |end| end + 1);
        if line_start > 0 {
            rest.cut_start(line_start);
        }
        let len = at - line_start;
        rest.drop_start(len);
        if let Some((fade_start, _)) = &mut rest.later_fade {
            *fade_start = fade_start.saturating_sub(len);
        }
        self.cut_end(at);
        self.later_fade = self.later_fade.filter(|&(start, _)| start < at);
        for part in [&mut *self, &mut rest] {
            part.text = TextPart::from(&*part.text);
        }
        rest
    }

    /// Take the text of `next`, which looks the same but for a fade, into
    /// this run.
    pub(crate) fn append(&mut self, next: &Self) {
        if self.tags.fade.is_none() && self.later_fade.is_none() {
            self.later_fade = next.tags.fade.map(|fade| (self.text.len(), fade));
        }
        self.text.append(&next.text);
        self.end = next.end;
    }
}

/// Split `text` into segments at the override blocks that change its tags,
/// which are read against `context`.
///
/// A block runs from a `{` to the next `}`; a `{` with no `}` after it is
/// text. Blocks without a backslash are comments and split nothing but
/// drawings.
///
/// In `\p` mode the text up to the next `{` is one drawing, in which a
/// backslash has no meaning.
///
/// A `banner` event starts with wrap style 2 instead of the script's. `\q`
/// changes the style for the `\n` escapes after it. The style in force at the
/// end of the text applies to the whole event, as do its place and its clips,
/// and every segment carries them. The karaoke of a segment is what the tags
/// right before it say.
///
/// The tags of the last segment are the ones in force at the end of the text.
/// It is empty when a block ends the text.
#[must_use]
pub fn segment_text_with_tags(
    text: &str,
    context: &TagContext<'_>,
    banner: bool,
) -> Vec<TextSegment> {
    read_segments(text, context, banner).0.into_vec()
}

/// The segments of `text` as [`segment_text_with_tags`] has them, and at which
/// times after the start of an event that lasts as long they are the same, in
/// milliseconds.
pub(crate) fn read_segments(
    text: &str,
    context: &TagContext<'_>,
    banner: bool,
) -> (Segments, RangeInclusive<i32>) {
    let mut segments = Segments::new();
    let mut reader = TagReader::new(context);
    let wrap_style = if banner { 2 } else { context.wrap_style };
    reader.tags.formatting.wrap_style = Some(wrap_style);
    let mut current_text = String::new();
    let mut segment_start = 0;
    let mut pos = 0;

    while pos < text.len() {
        let rest = &text[pos..];
        let is_drawing = reader.tags.drawing_mode.is_some_and(|level| level > 0);
        if let Some(block) = override_block(rest) {
            let block_end = pos + block.len() + "{}".len();
            if block.contains('\\') {
                if !current_text.is_empty() {
                    let text = mem::take(&mut current_text).into();
                    let tags = Arc::new(reader.tags.clone());
                    segments.push(TextSegment::new(text, segment_start..pos, tags));
                    reader.tags.karaoke = None;
                }
                reader.read_block(block);
                segment_start = block_end;
            }
            pos = block_end;
        } else if is_drawing {
            let end = pos + drawing_len(rest);
            if end == text.len() {
                current_text.push_str(rest);
                segment_start = pos;
                break;
            }
            let tags = Arc::new(reader.tags.clone());
            segments.push(TextSegment::new(text[pos..end].into(), pos..end, tags));
            reader.tags.karaoke = None;
            pos = end;
        } else {
            let plain = rest.find(['{', '\\', '\t']).unwrap_or(rest.len());
            if plain > 0 {
                current_text.push_str(&rest[..plain]);
                pos += plain;
                continue;
            }
            let soft_breaks = reader.tags.formatting.wrap_style == Some(2);
            pos += push_next_char(rest, soft_breaks, &mut current_text);
        }
    }

    let last_tags = Arc::new(reader.tags);
    let ends_in_segment = segments
        .last()
        .is_some_and(|segment| segment.end == text.len());
    if !ends_in_segment {
        let place = segment_start..text.len();
        let tags = Arc::clone(&last_tags);
        segments.push(TextSegment::new(current_text.into(), place, tags));
    }

    for segment in &mut segments {
        if !Arc::ptr_eq(&segment.tags, &last_tags) {
            segment.tags_mut().copy_event_tags(&last_tags);
        }
    }
    (segments, reader.standstill)
}

/// The inside of the override block `text` starts with, if it starts with one.
fn override_block(text: &str) -> Option<&str> {
    text.strip_prefix('{')?
        .split_once('}')
        .map(|(block, _)| block)
}

/// The length of the drawing that `text` starts with. A `{` at its start opens
/// no block and is part of it.
fn drawing_len(text: &str) -> usize {
    let next_brace = text.char_indices().skip(1).find(|&(_, c)| c == '{');
    next_brace.map_or(text.len(), |(at, _)| at)
}

/// Read the first character of `text`, or the escape it starts with, into
/// `out`. `\n` breaks the line with `soft_breaks` and is a space without; a
/// backslash that starts no escape is text. Returns the number of bytes read.
fn push_next_char(text: &str, soft_breaks: bool, out: &mut String) -> usize {
    let mut chars = text.chars();
    let first = chars.next();
    let escaped = match (first, chars.next()) {
        (Some('\\'), Some('N')) => '\n',
        (Some('\\'), Some('n')) if soft_breaks => '\n',
        (Some('\\'), Some('n')) => ' ',
        (Some('\\'), Some('h')) => '\u{00A0}',
        (Some('\\'), Some(brace @ ('{' | '}'))) => brace,
        _ => {
            out.extend(first.map(|c| if c == '\t' { ' ' } else { c }));
            return first.map_or(0, char::len_utf8);
        }
    };
    out.push(escaped);
    2
}

#[cfg(test)]
mod tests {
    use super::{segment_text_with_tags, TagContext, TextSegment};

    fn run(text: &str, fade_start: Option<usize>) -> TextSegment {
        let segments = segment_text_with_tags(r"{\fad(1,2)}a", &TagContext::default(), false);
        let mut run = segments[0].clone();
        run.text = text.into();
        let fade = run.tags_mut().fade.take().expect("a fade");
        run.later_fade = fade_start.map(|start| (start, fade));
        run
    }

    /// The text of a part, whether it is faded and where a fade starts in it.
    fn state(part: &TextSegment) -> (&str, bool, Option<usize>) {
        let later_fade = part.later_fade.map(|(start, _)| start);
        (&part.text, part.tags.fade.is_some(), later_fade)
    }

    #[test]
    fn a_run_goes_on_after_a_cut_in_its_line() {
        let mut start = run("abcd", None);
        let end = start.split_off(3);
        assert_eq!(state(&start), ("abc", false, None));
        assert_eq!(state(&end), ("d", false, None));
    }

    #[test]
    fn a_later_fade_stays_where_it_is() {
        let parts = |fade: usize| {
            let mut start = run("abcd", Some(fade));
            let end = start.split_off(2);
            [start, end].map(|part| state(&part).2)
        };
        assert_eq!(parts(1), [Some(1), Some(0)]);
        assert_eq!(parts(2), [None, Some(0)]);
        assert_eq!(parts(3), [None, Some(1)]);
    }

    #[test]
    fn a_part_on_a_later_line_is_like_the_start_of_that_line() {
        let parts = |fade: usize| {
            let mut start = run("a\nbcd", Some(fade));
            let end = start.split_off(3);
            (start, end)
        };
        let (start, end) = parts(1);
        assert_eq!(state(&start), ("a\nb", false, Some(1)));
        assert_eq!(state(&end), ("cd", true, None));
        let (_, end) = parts(4);
        assert_eq!(state(&end), ("cd", false, Some(1)));
    }
}
