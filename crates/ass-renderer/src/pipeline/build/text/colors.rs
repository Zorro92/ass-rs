//! Per-run colour resolution and logical-line splitting for the software
//! pipeline's text builder.

#[cfg(feature = "nostd")]
use alloc::{
    string::{String, ToString},
    vec::Vec,
};
#[cfg(not(feature = "nostd"))]
use std::{
    string::{String, ToString},
    vec::Vec,
};

use crate::pipeline::{
    tag_processor::{KaraokeStyle, ProcessedTags},
    text_segmenter::TextSegment,
};

use super::italic_end::has_letters;
use super::types::{RunCtx, TextDefaults};

/// Split the event's tagged segments into logical lines on explicit `\N`
/// newlines, preserving per-segment tags.
///
/// As in libass, a newline that ends an empty line (after another newline,
/// or at the start) makes a line of its own: one segment with no text and
/// the tags of that newline, which give it half its font's height. A
/// newline at the very end adds nothing.
pub(super) fn split_into_logical_lines(segments: Vec<TextSegment>) -> Vec<Vec<TextSegment>> {
    let mut logical_lines: Vec<Vec<TextSegment>> = Vec::new();
    let mut current_line_segments: Vec<TextSegment> = Vec::new();

    for segment in segments {
        if segment.text.is_empty() {
            continue;
        }
        if !segment.text.contains('\n') {
            current_line_segments.push(segment);
            continue;
        }
        let mut rest = segment.text.as_str();
        for (i, part) in segment.text.split('\n').enumerate() {
            rest = rest.get(part.len() + 1..).unwrap_or_default();
            if i > 0 {
                if current_line_segments.is_empty() {
                    current_line_segments.push(TextSegment {
                        text: String::new(),
                        start: segment.start,
                        end: segment.start,
                        tags: segment.tags.clone(),
                        ends_italics: false,
                    });
                }
                logical_lines.push(core::mem::take(&mut current_line_segments));
            }
            if !part.is_empty() {
                let mut piece = TextSegment {
                    text: part.to_string(),
                    ends_italics: segment.ends_italics && !has_letters(rest),
                    ..segment.clone()
                };
                if i > 0 {
                    piece.cut_from_start();
                }
                current_line_segments.push(piece);
            }
        }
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
pub(super) fn resolve_run_colors(
    tags: &ProcessedTags,
    defaults: &TextDefaults,
    ctx: &RunCtx,
) -> RunColors {
    let event = ctx.event;
    let time_cs = ctx.time_cs;
    let mut palette = run_palette(tags, defaults);
    let fill_opaque = palette[0][3] == 255 && palette[1][3] == 255;
    let shadow_under_fill = palette[0][3] != 0
        || tags
            .karaoke
            .and_then(|karaoke| karaoke.style)
            .is_some_and(|style| style != KaraokeStyle::Basic);
    let mut fading = false;

    // Apply fade effect
    if let Some(fade) = &tags.fade {
        // For \fad(t1,t2), t1 is fade-in duration, t2 is fade-out duration
        // Calculate actual fade times relative to event
        let event_start = event.start_time_cs().unwrap_or(0);
        let event_end = event.end_time_cs().unwrap_or(u32::MAX);

        let fade_alpha = if let Some(alpha_mid) = fade.alpha_middle {
            // Complex \fade(a1,a2,a3,t1,t2,t3,t4): a 5-segment piecewise
            // alpha over event-relative times (a1 before t1, ramp a1->a2
            // over t1..t2, hold a2 over t2..t3, ramp a2->a3 over t3..t4,
            // a3 after t4). ASS alphas are inverted (00=opaque).
            let (a1, a2, a3) = (
                fade.alpha_start as f32,
                alpha_mid as f32,
                fade.alpha_end as f32,
            );
            let t1 = event_start + fade.time_start;
            let t2 = t1 + fade.time_fade_in.unwrap_or(0);
            let t4 = event_start + fade.time_end;
            let t3 = t4.saturating_sub(fade.time_fade_out.unwrap_or(0));
            let ass_alpha = if time_cs <= t1 {
                a1
            } else if time_cs < t2 {
                a1 + (a2 - a1) * (time_cs - t1) as f32 / (t2 - t1).max(1) as f32
            } else if time_cs <= t3 {
                a2
            } else if time_cs < t4 {
                a2 + (a3 - a2) * (time_cs - t3) as f32 / (t4 - t3).max(1) as f32
            } else {
                a3
            };
            // Convert ASS alpha (00=opaque, FF=transparent) to opacity.
            255.0 - ass_alpha
        } else {
            // Simple fade - times are durations
            let fade_in_end = event_start + fade.time_start;
            let fade_out_start = event_end.saturating_sub(fade.time_end);

            if time_cs < fade_in_end {
                // During fade in
                let progress =
                    (time_cs.saturating_sub(event_start)) as f32 / fade.time_start.max(1) as f32;
                255.0 * progress.min(1.0)
            } else if time_cs >= fade_out_start && fade_out_start < event_end {
                // During fade out
                let progress =
                    (event_end.saturating_sub(time_cs)) as f32 / fade.time_end.max(1) as f32;
                255.0 * progress.min(1.0)
            } else {
                // Fully visible
                255.0
            }
        };

        let fade_factor = fade_alpha / 255.0;
        fading = fade_alpha < 255.0;
        for color in &mut palette {
            color[3] = (color[3] as f32 * fade_factor) as u8;
        }
    }

    let [fill, unsung, outline, shadow] = palette;
    RunColors {
        fill,
        unsung,
        outline,
        shadow,
        border_under_fill: fill_opaque && !fading,
        shadow_under_fill,
    }
}
