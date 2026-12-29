//! The font a run is shaped with, resolved from its tags and the event's
//! defaults. Wrapping, measuring and layout all shape a run with it, so they
//! agree on its size.

use fontdb::Database as FontDatabase;

use super::types::TextDefaults;
use crate::pipeline::shaping::{shape_text_cached, ShapeStyle, ShapedText};
use crate::pipeline::tag_processor::ProcessedTags;
use crate::utils::RenderError;

/// Family, size and style of a run's font.
pub(super) struct RunFont<'a> {
    pub(super) family: &'a str,
    /// Font size in frame pixels, with `\fscy` applied.
    pub(super) size: f32,
    style: ShapeStyle,
}

impl<'a> RunFont<'a> {
    /// The font of a run with `tags`; `screen_scale_y` is frame height over
    /// `PlayResY`, which libass scales font sizes by.
    pub(super) fn resolve(
        tags: &'a ProcessedTags,
        defaults: &TextDefaults<'a>,
        screen_scale_y: f32,
    ) -> Self {
        Self {
            family: tags.font.name.as_deref().unwrap_or(defaults.font_name),
            size: tags.font.size.unwrap_or(defaults.font_size_base)
                * screen_scale_y
                * (tags.font.scale_y.unwrap_or(defaults.scale_y) / 100.0),
            style: ShapeStyle {
                bold: tags.formatting.bold.unwrap_or(defaults.bold),
                italic: tags.formatting.italic.unwrap_or(defaults.italic),
                kerning: defaults.kerning,
                spaced: tags.font.spacing.unwrap_or(defaults.spacing) != 0.0,
            },
        }
    }

    /// Shape `text` with this font.
    pub(super) fn shape(
        &self,
        text: &str,
        fonts: &FontDatabase,
    ) -> Result<ShapedText, RenderError> {
        shape_text_cached(text, self.family, self.size, self.style, fonts)
    }
}
