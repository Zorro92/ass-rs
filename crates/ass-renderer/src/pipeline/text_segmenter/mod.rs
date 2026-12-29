//! Text segmentation for handling inline formatting changes

mod apply;
mod reset;
mod split;

use core::mem;

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::String, vec::Vec};

use super::tag_processor::{KaraokeData, ProcessedTags};
use crate::utils::RenderError;
use apply::process_tag_block;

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
}

impl TextSegment {
    /// Whether the text is a `\p` drawing.
    pub(crate) fn is_drawing(&self) -> bool {
        self.tags.drawing_mode.is_some_and(|level| level > 0)
    }

    /// Mark the segment as the rest of a run that a line break or a dropped
    /// space cut off from its start: as in libass, it is a run of its own,
    /// which the karaoke syllable of the start does not include.
    pub(crate) fn cut_from_start(&mut self) {
        self.tags.karaoke = self.tags.karaoke.map(KaraokeData::followed);
    }
}

/// Split `text` into segments at the override blocks that change its tags.
///
/// A block runs from a `{` to the next `}`; a `{` with no `}` after it is
/// text. Blocks without a backslash are comments and split nothing.
///
/// `script_wrap_style` is the script's `WrapStyle`; a `banner` event starts
/// with wrap style 2 instead. `\q` changes the style for the `\n` escapes
/// after it. The style in force at the end of the text applies to the whole
/// event, as do its place and its clips, and every segment carries them. The
/// karaoke of a segment is what the tags right before it say.
pub fn segment_text_with_tags(
    text: &str,
    script_wrap_style: u8,
    banner: bool,
) -> Result<Vec<TextSegment>, RenderError> {
    let mut segments = Vec::new();
    let mut current_tags = ProcessedTags::default();
    current_tags.formatting.wrap_style = banner.then_some(2);
    let mut current_text = String::new();
    let mut segment_start = 0;
    let mut pos = 0;

    while pos < text.len() {
        let rest = &text[pos..];
        if let Some(block) = override_block(rest) {
            let block_end = pos + block.len() + "{}".len();
            if block.contains('\\') {
                if !current_text.is_empty() {
                    segments.push(TextSegment {
                        text: mem::take(&mut current_text),
                        start: segment_start,
                        end: pos,
                        tags: current_tags.clone(),
                        ends_italics: false,
                    });
                    current_tags.karaoke = None;
                }
                process_tag_block(block, &mut current_tags)?;
                segment_start = block_end;
            }
            pos = block_end;
        } else {
            let wrap_style = current_tags.formatting.wrap_style;
            let soft_breaks = wrap_style.unwrap_or(script_wrap_style) == 2;
            pos += push_next_char(rest, soft_breaks, &mut current_text);
        }
    }

    current_tags
        .formatting
        .wrap_style
        .get_or_insert(script_wrap_style);
    let last_tags = current_tags.clone();
    if !current_text.is_empty() || segments.is_empty() {
        segments.push(TextSegment {
            text: current_text,
            start: segment_start,
            end: text.len(),
            tags: current_tags,
            ends_italics: false,
        });
    }

    for segment in &mut segments {
        segment.tags.copy_event_tags(&last_tags);
    }
    Ok(segments)
}

/// The inside of the override block `text` starts with, if it starts with one.
fn override_block(text: &str) -> Option<&str> {
    text.strip_prefix('{')?
        .split_once('}')
        .map(|(block, _)| block)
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

// Re-export helper functions from tag_processor
pub use super::tag_processor::{parse_alpha, parse_color, parse_move_args, parse_pos_args};
