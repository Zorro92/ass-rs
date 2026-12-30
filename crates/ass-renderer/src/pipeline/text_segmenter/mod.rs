//! Text segmentation for handling inline formatting changes

use core::mem;

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::String, vec::Vec};

use super::tag_processor::{KaraokeData, ProcessedTags, TagContext, TagReader};

/// A text segment with its own formatting
#[derive(Debug, Clone)]
pub struct TextSegment {
    /// The plain text content
    pub text: String,
    /// Starting position in original text
    pub start: usize,
    /// Ending position in original text  
    pub end: usize,
    /// Active tags for this segment
    pub tags: ProcessedTags,
    /// Whether upright text follows the last letter, which is italic, so that
    /// the letter needs room for its slant.
    pub ends_italics: bool,
    /// Where in `text` a fade starts and its alpha. As in libass, the text
    /// on the same line still looks like the start of the segment.
    pub later_fade: Option<(usize, i32)>,
}

impl TextSegment {
    /// Whether the text is a `\p` drawing.
    pub(crate) fn is_drawing(&self) -> bool {
        self.tags.drawing_mode.is_some_and(|level| level > 0)
    }

    /// Drop the first `len` bytes of the text. As in libass, the rest is a run
    /// of its own, which the karaoke syllable of the start does not include
    /// and a fade does that started in the part dropped.
    pub(crate) fn cut_start(&mut self, len: usize) {
        self.text.drain(..len);
        self.tags.karaoke = self.tags.karaoke.map(KaraokeData::followed);
        if let Some((at, fade)) = self.later_fade.take() {
            if at <= len {
                self.tags.fade = Some(fade);
            } else {
                self.later_fade = Some((at - len, fade));
            }
        }
    }

    /// Start a new line at the byte `at` of the text.
    pub(crate) fn break_line(&mut self, at: usize) {
        self.text.insert(at, '\n');
        if let Some((fade_start, _)) = &mut self.later_fade {
            *fade_start += usize::from(*fade_start >= at);
        }
    }

    /// Take the text of `next`, which looks the same but for a fade, into
    /// this run.
    pub(crate) fn append(&mut self, next: &Self) {
        if self.tags.fade.is_none() && self.later_fade.is_none() {
            self.later_fade = next.tags.fade.map(|fade| (self.text.len(), fade));
        }
        self.text.push_str(&next.text);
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
    let mut segments = Vec::new();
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
                    segments.push(TextSegment {
                        text: mem::take(&mut current_text),
                        start: segment_start,
                        end: pos,
                        tags: reader.tags.clone(),
                        ends_italics: false,
                        later_fade: None,
                    });
                    reader.tags.karaoke = None;
                }
                reader.read_block(block);
                segment_start = block_end;
            }
            pos = block_end;
        } else if is_drawing {
            let end = pos + drawing_len(rest);
            segments.push(TextSegment {
                text: text[pos..end].into(),
                start: pos,
                end,
                tags: reader.tags.clone(),
                ends_italics: false,
                later_fade: None,
            });
            reader.tags.karaoke = None;
            pos = end;
        } else {
            let soft_breaks = reader.tags.formatting.wrap_style == Some(2);
            pos += push_next_char(rest, soft_breaks, &mut current_text);
        }
    }

    let last_tags = reader.tags;
    let ends_in_segment = segments
        .last()
        .is_some_and(|segment| segment.end == text.len());
    if !ends_in_segment {
        segments.push(TextSegment {
            text: current_text,
            start: segment_start,
            end: text.len(),
            tags: last_tags.clone(),
            ends_italics: false,
            later_fade: None,
        });
    }

    for segment in &mut segments {
        segment.tags.copy_event_tags(&last_tags);
    }
    segments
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
