//! The font a run is shaped with and the width it takes up, resolved from its
//! tags and the event's defaults. Wrapping, measuring and layout all use it,
//! so they agree on a run's size.

use super::types::TextDefaults;
use crate::pipeline::font_set::FontSet;
use crate::pipeline::shaping::{run_stretch, shape_text_cached, ShapeStyle, ShapedText};
use crate::pipeline::tag_processor::ProcessedTags;
use crate::pipeline::text_segmenter::TextSegment;
use crate::utils::{to_64ths, RenderError};

/// Family, size and style of a run's font, and its horizontal layout.
pub(super) struct RunFont<'a> {
    pub(super) family: &'a str,
    /// Font size in frame pixels, with `\fscy` applied unless it is 0.
    pub(super) size: f32,
    /// Whether an `\fscy` of 0 leaves the text without height. It is not
    /// drawn then, but takes up its width.
    pub(super) flat: bool,
    style: ShapeStyle,
    /// Letter spacing in frame pixels, before `stretch`.
    pub(super) spacing: f32,
    /// Drawn width over shaped width.
    pub(super) stretch: f32,
}

impl<'a> RunFont<'a> {
    /// The font of a run with `tags`; `screen_scale` is the frame size over
    /// `PlayRes`. As in libass, its height scales font sizes on both axes and
    /// its width scales the letter spacing, which `\fscx` stretches too; as
    /// drawn, that is a whole number of 64ths of a pixel.
    pub(super) fn resolve(
        tags: &'a ProcessedTags,
        defaults: &TextDefaults<'a>,
        screen_scale: (f32, f32),
    ) -> Self {
        let scale_x = tags.font.scale_x.unwrap_or(defaults.scale_x);
        let scale_y = tags.font.scale_y.unwrap_or(defaults.scale_y);
        let stretch = run_stretch(scale_x, scale_y);
        let spacing = tags.font.spacing.unwrap_or(defaults.spacing) * screen_scale.0;
        let drawn_spacing = to_64ths(spacing * scale_x / 100.0);
        let flat = scale_y == 0.0;
        Self {
            family: tags.font.name.as_deref().unwrap_or(defaults.font_name),
            size: tags.font.size.unwrap_or(defaults.font_size_base).abs()
                * screen_scale.1
                * if flat { 1.0 } else { scale_y / 100.0 },
            flat,
            style: ShapeStyle {
                weight: tags.formatting.weight.unwrap_or(defaults.weight),
                italic: tags.formatting.italic.unwrap_or(defaults.italic),
                kerning: defaults.kerning,
                language: defaults.language,
                spaced: spacing != 0.0,
            },
            spacing: if stretch == 0.0 {
                0.0
            } else {
                drawn_spacing / stretch
            },
            stretch,
        }
    }

    /// Whether there is letter spacing, however little.
    pub(super) fn is_spaced(&self) -> bool {
        self.style.spaced
    }

    /// Shape `text` with this font.
    pub(super) fn shape(&self, text: &str, fonts: &FontSet) -> Result<ShapedText, RenderError> {
        shape_text_cached(text, self.family, self.size, self.style, fonts)
    }

    /// Shape the text of `run`, with room for the slant of its last letter
    /// where upright text follows.
    pub(super) fn shape_run(
        &self,
        run: &TextSegment,
        fonts: &FontSet,
    ) -> Result<ShapedText, RenderError> {
        let mut shaped = self.shape(&run.text, fonts)?;
        if run.ends_italics {
            shaped.make_room_for_last_letter(&run.text, self.spacing);
        }
        if self.flat {
            shaped.flatten();
        }
        Ok(shaped)
    }

    /// The width `shaped` takes up on its line.
    pub(super) fn width(&self, shaped: &ShapedText) -> f32 {
        shaped.spaced_width(self.spacing) * self.stretch
    }
}
