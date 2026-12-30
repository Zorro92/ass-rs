//! `\rName`: draw the segments after the tag in the named style.
//!
//! The segmenter clears the per-character overrides at `\r` and records the
//! style name; here every override that is still unset is filled from that
//! style, so the rest of the text build sees the named style's values exactly
//! as if they had been set with override tags. An unknown name keeps the
//! event's own style, as in libass.

#[cfg(feature = "nostd")]
use alloc::{string::ToString, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::ToString, vec::Vec};

use super::super::OwnedStyle;
use super::types::TextDefaults;
use crate::pipeline::{
    tag_processor::{AlignmentTag, ProcessedTags},
    text_segmenter::TextSegment,
};

impl super::super::SoftwarePipeline {
    /// Fill the unset overrides of every segment that follows a `\rName` tag
    /// from the named style, and return the styles that were found (the
    /// effects builder reads the border style from them).
    pub(super) fn apply_reset_styles(&self, segments: &mut [TextSegment]) -> Vec<OwnedStyle> {
        let mut found: Vec<OwnedStyle> = Vec::new();
        for segment in segments.iter_mut() {
            let Some(name) = segment.tags.reset.as_deref() else {
                continue;
            };
            if !found.iter().any(|style| style.name == name) {
                match self.styles_map.get(name) {
                    Some(style) => found.push(style.clone()),
                    None => continue,
                }
            }
            if let Some(style) = found.iter().find(|style| style.name == name) {
                let defaults = self.resolve_text_defaults(Some(style));
                fill_unset(&mut segment.tags, &defaults);
            }
        }
        found
    }

    /// The numpad alignment of the event with `tags`, whose own style gives
    /// the `defaults`.
    pub(super) fn event_alignment(&self, tags: &ProcessedTags, defaults: &TextDefaults) -> u8 {
        match &tags.formatting.alignment {
            Some(AlignmentTag::Numpad(numpad)) => *numpad,
            Some(AlignmentTag::OfStyle(Some(name))) => self
                .styles_map
                .get(name)
                .map_or(defaults.alignment, OwnedStyle::numpad_alignment),
            Some(AlignmentTag::OfStyle(None)) | None => defaults.alignment,
        }
    }
}

/// The style `segment` is drawn in: the one its `\rName` names, if it is among
/// `reset_styles`, else the event's `style`.
pub(super) fn segment_style<'a>(
    segment: &TextSegment,
    reset_styles: &'a [OwnedStyle],
    style: Option<&'a OwnedStyle>,
) -> Option<&'a OwnedStyle> {
    let name = segment.tags.reset.as_deref();
    name.and_then(|name| reset_styles.iter().find(|style| style.name == name))
        .or(style)
}

/// Set every per-character override of `tags` that is still unset to its value
/// in `defaults`.
fn fill_unset(tags: &mut ProcessedTags, defaults: &TextDefaults) {
    let colors = &mut tags.colors;
    colors.primary.get_or_insert(defaults.primary_color);
    colors.secondary.get_or_insert(defaults.secondary_color);
    colors.outline.get_or_insert(defaults.outline_color);
    colors.shadow.get_or_insert(defaults.back_color);
    colors.alpha1.get_or_insert(defaults.primary_color[3]);
    colors.alpha2.get_or_insert(defaults.secondary_color[3]);
    colors.alpha3.get_or_insert(defaults.outline_color[3]);
    colors.alpha4.get_or_insert(defaults.back_color[3]);

    let font = &mut tags.font;
    font.name
        .get_or_insert_with(|| defaults.font_name.to_string());
    font.size.get_or_insert(defaults.font_size_base);
    font.scale_x.get_or_insert(defaults.scale_x);
    font.scale_y.get_or_insert(defaults.scale_y);
    font.spacing.get_or_insert(defaults.spacing);
    font.rotation_z.get_or_insert(defaults.angle);

    let formatting = &mut tags.formatting;
    formatting.weight.get_or_insert(defaults.weight);
    formatting.italic.get_or_insert(defaults.italic);
    formatting.underline.get_or_insert(defaults.underline);
    formatting.strikeout.get_or_insert(defaults.strikeout);
    formatting.border_x.get_or_insert(defaults.outline);
    formatting.border_y.get_or_insert(defaults.outline);
    formatting.shadow_x.get_or_insert(defaults.shadow);
    formatting.shadow_y.get_or_insert(defaults.shadow);
}
