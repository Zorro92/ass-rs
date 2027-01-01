//! Per-run colour resolution and logical-line splitting for the software
//! pipeline's text builder.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

use core::mem;
use core::ops::Range;

use smallvec::{smallvec, SmallVec};

use crate::pipeline::{
    tag_processor::{faded, KaraokeStyle, ProcessedTags},
    text_segmenter::{Segments, TextSegment},
    TextPart,
};
use crate::utils::Moment;

use super::trim::has_visible_text;
use super::types::TextDefaults;

/// Split the event's tagged segments into lines, at `\N` newlines and where they
/// were broken, preserving per-segment tags.
///
/// As in libass, a newline that ends a line with nothing to see on it counts
/// towards that line's height: it adds a segment with no text and the tags of
/// the newline. That segment is the whole line after another newline or at the
/// start, which gives it half its font's height. A newline at the very end adds
/// no line.
pub(super) fn split_into_logical_lines(segments: Segments) -> SmallVec<[Segments; 1]> {
    if segments.is_empty() {
        return SmallVec::new();
    }
    let goes_on = |segment: &TextSegment| !segment.text.is_empty() && !has_line_end(segment);
    if segments.iter().all(goes_on) {
        return smallvec![segments];
    }
    let mut logical_lines = SmallVec::new();
    let mut line = Segments::new();

    let mut broken: Option<TextSegment> = None;
    for mut segment in segments {
        if segment.text.is_empty() {
            continue;
        }
        if broken.as_ref().is_some_and(|run| segment.is_of_run(run)) {
            segment.cut_start(0);
        }
        let ends = line_ends(&segment);
        if ends.is_empty() {
            line.push(segment);
            continue;
        }
        let mut start = 0;
        for (end, is_newline) in ends {
            line.extend(part_of(&segment, start..end));
            if is_newline && !has_visible_text(&line) {
                line.push(TextSegment {
                    text: TextPart::default(),
                    end: segment.start,
                    roomy_letter: None,
                    later_fade: None,
                    breaks: Vec::new(),
                    piece: None,
                    ..segment.clone()
                });
            }
            logical_lines.push(mem::take(&mut line));
            start = end + usize::from(is_newline);
        }
        line.extend(part_of(&segment, start..segment.text.len()));
        broken = Some(segment);
    }

    if !line.is_empty() {
        logical_lines.push(line);
    }

    logical_lines
}

/// Whether a line ends in `segment`.
fn has_line_end(segment: &TextSegment) -> bool {
    !segment.breaks.is_empty() || segment.text.contains('\n')
}

/// Where the lines that end in `segment` do so, and whether with a newline.
pub(super) fn line_ends(segment: &TextSegment) -> Vec<(usize, bool)> {
    let newlines = segment.text.match_indices('\n');
    let breaks = segment.breaks.iter().map(|&at| (at, false));
    let mut ends: Vec<_> = newlines.map(|(at, _)| (at, true)).chain(breaks).collect();
    ends.sort_unstable();
    ends
}

/// The bytes `part` of `segment`, if there are any.
fn part_of(segment: &TextSegment, part: Range<usize>) -> Option<TextSegment> {
    if part.is_empty() {
        return None;
    }
    let mut piece = segment.clone();
    if part.start > 0 {
        piece.cut_start(part.start);
    }
    piece.cut_end(part.len());
    Some(piece)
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

/// Resolve the colours of a run at a `moment`, applying the alpha overrides and
/// any `\fad`/`\fade` effect.
///
/// Like libass, the border keeps the area under the fill only while the
/// primary and secondary colours are opaque and no fade is in progress, and
/// the shadow keeps it unless the fill is fully transparent (or the run uses
/// `\kf`/`\K`/`\ko` karaoke).
pub(super) fn resolve_run_colors(
    tags: &ProcessedTags,
    defaults: &TextDefaults,
    moment: Moment,
) -> RunColors {
    let palette = run_palette(tags, defaults);
    let fill_opaque = palette[0][3] == 255 && palette[1][3] == 255;
    let shadow_under_fill = palette[0][3] != 0
        || tags
            .karaoke
            .and_then(|karaoke| karaoke.style)
            .is_some_and(|style| style != KaraokeStyle::Basic);
    let fade = tags.fade.map_or(0, |fade| fade.alpha_at(moment));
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
