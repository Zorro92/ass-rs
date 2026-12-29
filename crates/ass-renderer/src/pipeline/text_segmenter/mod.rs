//! Text segmentation for handling inline formatting changes

mod apply;
mod reset;
mod split;

use core::mem;

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::String, vec::Vec};

use super::tag_processor::ProcessedTags;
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
}

/// Split `text` into segments at the override blocks that change its tags.
///
/// A block runs from a `{` to the next `}`; a `{` with no `}` after it is
/// text. Blocks without a backslash are comments and split nothing.
///
/// `script_wrap_style` is the script's `WrapStyle`; a `banner` event starts
/// with wrap style 2 instead. `\q` changes the style for the `\n` escapes
/// after it. The style in force at the end of the text applies to the whole
/// event, as do its clips, and every segment carries them.
pub fn segment_text_with_tags(
    text: &str,
    script_wrap_style: u8,
    banner: bool,
) -> Result<Vec<TextSegment>, RenderError> {
    let mut segments = Vec::new();
    let mut current_tags = ProcessedTags::default();
    current_tags.formatting.wrap_style = banner.then_some(2);
    let mut karaoke_clock = 0u32;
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
                    });
                }
                process_tag_block(block, &mut current_tags, &mut karaoke_clock)?;
                segment_start = block_end;
            }
            pos = block_end;
        } else {
            let wrap_style = current_tags.formatting.wrap_style;
            let soft_breaks = wrap_style.unwrap_or(script_wrap_style) == 2;
            pos += push_next_char(rest, soft_breaks, &mut current_text);
        }
    }

    let wrap_style = current_tags.formatting.wrap_style;
    let clip = current_tags.clip.clone();
    let clip_animations = current_tags.clip_animations.clone();
    let clip_drawing = current_tags.clip_drawing.clone();
    if !current_text.is_empty() || segments.is_empty() {
        segments.push(TextSegment {
            text: current_text,
            start: segment_start,
            end: text.len(),
            tags: current_tags,
        });
    }

    for segment in &mut segments {
        segment.tags.formatting.wrap_style = Some(wrap_style.unwrap_or(script_wrap_style));
        segment.tags.clip.clone_from(&clip);
        segment.tags.clip_animations.clone_from(&clip_animations);
        segment.tags.clip_drawing.clone_from(&clip_drawing);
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
