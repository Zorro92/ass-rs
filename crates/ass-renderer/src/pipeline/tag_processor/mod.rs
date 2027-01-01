//! Reading the override tags of events the way libass does (see `reader`).

mod alignment;
mod boldness;
mod clip;
mod colors;
mod context;
mod event_tags;
mod fade;
mod hex_value;
mod karaoke;
mod reader;
mod reset;
mod split;
mod step;
mod tag_name;
mod timing;
mod types;

pub use alignment::{parse_alignment_tag, AlignmentTag};
pub use boldness::Boldness;
pub use clip::ClipDrawing;
pub use context::{StyleValues, TagContext};
pub(crate) use fade::faded;
pub use fade::Fade;
pub use hex_value::{ass_alpha_to_opacity, parse_alpha, parse_ass_alpha, parse_color};
pub use karaoke::{KaraokeData, KaraokeStyle};
pub(crate) use reader::TagReader;
pub use types::{
    ClipData, ColorOverrides, FontOverrides, FormattingOverrides, LineBreakType, ProcessedTags,
};

use crate::utils::RenderError;
#[cfg(feature = "nostd")]
use alloc::string::{String, ToString};
use ass_core::analysis::events::TextAnalysis;
use ass_core::ExtensionRegistry;
#[cfg(not(feature = "nostd"))]
use std::string::{String, ToString};

/// The state all the tags of an event leave at its end, read at its start in
/// the default style, and its text without them.
pub fn process_event_tags(
    text: &str,
    _registry: Option<&ExtensionRegistry>,
) -> Result<(ProcessedTags, String), RenderError> {
    // Analyze text to extract tags
    #[cfg(feature = "plugins")]
    let analysis = TextAnalysis::analyze_with_registry(text, _registry)
        .map_err(|e| RenderError::InvalidScript(e.to_string()))?;

    #[cfg(not(feature = "plugins"))]
    let analysis =
        TextAnalysis::analyze(text).map_err(|e| RenderError::InvalidScript(e.to_string()))?;

    let context = TagContext::default();
    let mut reader = TagReader::new(&context);
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('{') {
        let (block, after) = after.split_once('}').unwrap_or_default();
        reader.read_block(block);
        rest = after;
    }
    let mut processed = reader.tags;

    // Process line breaks and special characters
    // Note: ass-core's TextAnalysis already converts \N, \n, \h to actual characters
    let plain_text = analysis.plain_text();
    let mut clean_text = String::new();

    for ch in plain_text.chars() {
        match ch {
            '\n' => {
                // Track line break positions
                // We can't distinguish between \N (hard) and \n (soft) after conversion
                // For now, treat all as hard breaks
                processed
                    .line_breaks
                    .push(LineBreakType::Hard(clean_text.len()));
                clean_text.push('\n');
            }
            '\u{00A0}' => {
                // Non-breaking space (from \h)
                processed.nbsp_positions.push(clean_text.len());
                clean_text.push('\u{00A0}');
            }
            _ => {
                clean_text.push(ch);
            }
        }
    }

    Ok((processed, clean_text))
}
