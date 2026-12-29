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
        for (i, part) in segment.text.split('\n').enumerate() {
            if i > 0 {
                if current_line_segments.is_empty() {
                    current_line_segments.push(TextSegment {
                        text: String::new(),
                        start: segment.start,
                        end: segment.start,
                        tags: segment.tags.clone(),
                    });
                }
                logical_lines.push(core::mem::take(&mut current_line_segments));
            }
            if !part.is_empty() {
                current_line_segments.push(TextSegment {
                    text: part.to_string(),
                    start: segment.start,
                    end: segment.end,
                    tags: segment.tags.clone(),
                });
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
    pub(super) outline: [u8; 4],
    pub(super) shadow: [u8; 4],
    pub(super) border_under_fill: bool,
    pub(super) shadow_under_fill: bool,
}

/// Resolve the primary, outline, and shadow colours for a run, applying the
/// `\1a`/`\3a`/`\4a` alpha overrides and any `\fad`/`\fade` effect.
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
    let default_primary_color = defaults.primary_color;
    let default_outline_color = defaults.outline_color;
    let default_back_color = defaults.back_color;
    let event = ctx.event;
    let time_cs = ctx.time_cs;

    // Get colors with proper inheritance
    let mut color = tags.colors.primary.unwrap_or(default_primary_color);
    let mut outline_color = tags.colors.outline.unwrap_or(default_outline_color);
    let mut shadow_color = tags.colors.shadow.unwrap_or(default_back_color);

    // `\c`/`\3c`/`\4c` override only RGB; their 6-digit form carries no
    // alpha (parse_bgr_color yields 0). Alpha is inherited from the style
    // and may be overridden by `\alpha`/`\1a`-family tags below, so restore
    // the inherited alpha here rather than letting the override zero it out.
    color[3] = default_primary_color[3];
    outline_color[3] = default_outline_color[3];
    shadow_color[3] = default_back_color[3];

    // Apply individual alpha overrides (ASS alpha is inverted: 00=opaque, FF=transparent)
    if let Some(alpha) = tags.colors.alpha1 {
        // Alpha is already inverted in parse_alpha (255 = opaque, 0 = transparent)
        color[3] = alpha;
    }
    if let Some(alpha) = tags.colors.alpha3 {
        // Alpha is already inverted in parse_alpha
        outline_color[3] = alpha;
    }
    if let Some(alpha) = tags.colors.alpha4 {
        // Alpha is already inverted in parse_alpha
        shadow_color[3] = alpha;
    }

    let secondary_alpha = tags.colors.alpha2.unwrap_or(defaults.secondary_color[3]);
    let fill_opaque = color[3] == 255 && secondary_alpha == 255;
    let shadow_under_fill = color[3] != 0
        || tags
            .karaoke
            .as_ref()
            .is_some_and(|k| !matches!(k.style, KaraokeStyle::Basic));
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

        // Apply fade to all color components (primary, outline, shadow)
        let fade_factor = fade_alpha / 255.0;
        fading = fade_alpha < 255.0;

        color[3] = (color[3] as f32 * fade_factor) as u8;
        outline_color[3] = (outline_color[3] as f32 * fade_factor) as u8;
        shadow_color[3] = (shadow_color[3] as f32 * fade_factor) as u8;
    }

    RunColors {
        fill: color,
        outline: outline_color,
        shadow: shadow_color,
        border_under_fill: fill_opaque && !fading,
        shadow_under_fill,
    }
}
