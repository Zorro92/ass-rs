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
use crate::pipeline::{tag_processor::ProcessedTags, text_segmenter::TextSegment};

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
                self.fill_from_style(&mut segment.tags, style);
            }
        }
        found
    }

    /// Set every per-character override of `tags` that is still unset to the
    /// value `style` gives it.
    fn fill_from_style(&self, tags: &mut ProcessedTags, style: &OwnedStyle) {
        let defaults = self.resolve_text_defaults(Some(style), 1.0);
        let colors = &mut tags.colors;
        colors.primary.get_or_insert(defaults.primary_color);
        colors.secondary.get_or_insert(defaults.secondary_color);
        colors.outline.get_or_insert(defaults.outline_color);
        colors.shadow.get_or_insert(defaults.back_color);
        if colors.alpha1.is_none() && colors.alpha.is_none() {
            colors.alpha1 = Some(defaults.primary_color[3]);
        }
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
        if font.rotation_z.is_none() && font.angle.is_none() {
            font.rotation_z = style.angle.trim().parse::<f32>().ok();
        }

        let formatting = &mut tags.formatting;
        formatting.bold.get_or_insert(defaults.bold);
        formatting.italic.get_or_insert(defaults.italic);
        formatting.underline.get_or_insert(defaults.underline);
        formatting.strikeout.get_or_insert(defaults.strikeout);
        formatting
            .border
            .get_or_insert(style.outline.trim().parse::<f32>().unwrap_or(2.0));
        formatting
            .shadow
            .get_or_insert(style.shadow.trim().parse::<f32>().unwrap_or(2.0));
    }
}
