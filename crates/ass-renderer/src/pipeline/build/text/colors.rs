//! Per-run colour resolution and logical-line splitting for the software
//! pipeline's text builder.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::String, vec::Vec};

use crate::pipeline::{
    tag_processor::{faded, KaraokeStyle, ProcessedTags},
    text_segmenter::TextSegment,
};

use super::trim::has_visible_text;
use super::types::TextDefaults;

/// Split the event's tagged segments into logical lines on explicit `\N`
/// newlines, preserving per-segment tags.
///
/// As in libass, a newline that ends a line with nothing to see on it counts
/// towards that line's height: it adds a segment with no text and the tags of
/// the newline. That segment is the whole line after another newline or at the
/// start, which gives it half its font's height. A newline at the very end adds
/// no line.
pub(super) fn split_into_logical_lines(segments: Vec<TextSegment>) -> Vec<Vec<TextSegment>> {
    let mut logical_lines: Vec<Vec<TextSegment>> = Vec::new();
    let mut current_line_segments: Vec<TextSegment> = Vec::new();

    let mut broken: Option<TextSegment> = None;
    for mut segment in segments {
        if segment.text.is_empty() {
            continue;
        }
        if broken.as_ref().is_some_and(|run| segment.is_of_run(run)) {
            segment.cut_start(0);
        }
        if !segment.text.contains('\n') {
            current_line_segments.push(segment);
            continue;
        }
        let mut next_line = 0;
        for (i, part) in segment.text.split('\n').enumerate() {
            let start = next_line;
            next_line += part.len() + 1;
            if i > 0 {
                if !has_visible_text(&current_line_segments) {
                    current_line_segments.push(TextSegment {
                        text: String::new(),
                        start: segment.start,
                        end: segment.start,
                        tags: segment.tags.clone(),
                        roomy_letter: None,
                        later_fade: None,
                        piece: None,
                    });
                }
                logical_lines.push(core::mem::take(&mut current_line_segments));
            }
            if !part.is_empty() {
                let mut piece = segment.clone();
                if i > 0 {
                    piece.cut_start(start);
                }
                piece.cut_end(part.len());
                current_line_segments.push(piece);
            }
        }
        broken = Some(segment);
    }

    if !current_line_segments.is_empty() {
        logical_lines.push(current_line_segments);
    }

    logical_lines
}

/// Colours of one run plus how its border and shadow treat the area under
/// the fill.
pub(super) struct RunColors {
    pub(super) fill: [u8; 4],
    /// The fill of karaoke text that is not sung yet.
    pub(super) unsung: [u8; 4],
    pub(super) outline: [u8; 4],
    pub(super) shadow: [u8; 4],
    pub(super) border_under_fill: bool,
    pub(super) shadow_under_fill: bool,
}

/// The primary, secondary, outline and shadow colour of a run with `tags`,
/// before any fade. The colour tags carry no alpha: it comes from the alpha
/// tags or else the style.
pub(super) fn run_palette(tags: &ProcessedTags, defaults: &TextDefaults) -> [[u8; 4]; 4] {
    let colors = &tags.colors;
    [
        (colors.primary, colors.alpha1, defaults.primary_color),
        (colors.secondary, colors.alpha2, defaults.secondary_color),
        (colors.outline, colors.alpha3, defaults.outline_color),
        (colors.shadow, colors.alpha4, defaults.back_color),
    ]
    .map(|(color, alpha, default)| {
        let [red, green, blue, _] = color.unwrap_or(default);
        [red, green, blue, alpha.unwrap_or(default[3])]
    })
}

/// Resolve the colours of a run, applying the alpha overrides and any
/// `\fad`/`\fade` effect.
///
/// Like libass, the border keeps the area under the fill only while the
/// primary and secondary colours are opaque and no fade is in progress, and
/// the shadow keeps it unless the fill is fully transparent (or the run uses
/// `\kf`/`\K`/`\ko` karaoke).
pub(super) fn resolve_run_colors(tags: &ProcessedTags, defaults: &TextDefaults) -> RunColors {
    let palette = run_palette(tags, defaults);
    let fill_opaque = palette[0][3] == 255 && palette[1][3] == 255;
    let shadow_under_fill = palette[0][3] != 0
        || tags
            .karaoke
            .and_then(|karaoke| karaoke.style)
            .is_some_and(|style| style != KaraokeStyle::Basic);
    let fade = tags.fade.unwrap_or(0);
    let [fill, unsung, outline, shadow] =
        palette.map(|[red, green, blue, opacity]| [red, green, blue, faded(opacity, fade)]);
    RunColors {
        fill,
        unsung,
        outline,
        shadow,
        border_under_fill: fill_opaque && fade == 0,
        shadow_under_fill,
    }
}
