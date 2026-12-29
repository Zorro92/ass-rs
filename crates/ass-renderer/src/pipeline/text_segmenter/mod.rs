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
pub fn segment_text_with_tags(text: &str) -> Result<Vec<TextSegment>, RenderError> {
    let mut segments = Vec::new();
    let mut current_tags = ProcessedTags::default();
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
            pos += push_next_char(rest, &mut current_text);
        }
    }

    if !current_text.is_empty() || segments.is_empty() {
        segments.push(TextSegment {
            text: current_text,
            start: segment_start,
            end: text.len(),
            tags: current_tags,
        });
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
/// `out`. Returns the number of bytes read.
fn push_next_char(text: &str, out: &mut String) -> usize {
    let mut chars = text.chars();
    let first = chars.next();
    match (first, chars.next()) {
        (Some('\\'), Some('N' | 'n')) => out.push('\n'),
        (Some('\\'), Some('h')) => out.push('\u{00A0}'),
        (Some('\\'), Some(next)) => out.extend(['\\', next]),
        _ => {
            out.extend(first);
            return first.map_or(0, char::len_utf8);
        }
    }
    text.len() - chars.as_str().len()
}

// Re-export helper functions from tag_processor
pub use super::tag_processor::{parse_alpha, parse_color, parse_move_args, parse_pos_args};
