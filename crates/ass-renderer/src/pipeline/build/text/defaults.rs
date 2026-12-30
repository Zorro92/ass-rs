//! Style-derived defaults (font, size, colours, formatting) resolved once per
//! event for the software pipeline.

use super::super::style::{style_flag, OwnedStyle};
use super::types::TextDefaults;
use crate::pipeline::tag_processor::StyleValues;

impl super::super::SoftwarePipeline {
    /// Resolve the style-derived defaults (font, size, colours, and formatting)
    /// shared by every segment of the event.
    pub(in super::super) fn resolve_text_defaults<'a>(
        &self,
        style: &'a OwnedStyle,
    ) -> TextDefaults<'a> {
        let (scale_x, scale_y) = style.scale();
        TextDefaults {
            font_name: &style.fontname,
            font_size_base: style.font_size(),
            bold: style.bold,
            italic: style_flag(&style.italic),
            underline: style_flag(&style.underline),
            strikeout: style_flag(&style.strikeout),
            primary_color: Self::parse_ass_color(&style.primary_colour),
            secondary_color: Self::parse_ass_color(&style.secondary_colour),
            outline_color: Self::parse_ass_color(&style.outline_colour),
            back_color: Self::parse_ass_color(&style.back_colour),
            outline: style.border_width(),
            shadow: style.shadow_offset(),
            scale_x,
            scale_y,
            spacing: style.letter_spacing(),
            alignment: style.numpad_alignment(),
            angle: style.rotation(),
            kerning: self.kerning,
            language: self.language,
        }
    }
}

impl TextDefaults<'_> {
    /// The style's ScaleX and ScaleY, 1 for 100 percent.
    pub(super) fn scale(&self) -> (f64, f64) {
        (self.scale_x, self.scale_y)
    }

    /// The values tags start from when they change them step by step.
    pub(in super::super) fn style_values(&self) -> StyleValues {
        StyleValues {
            font_size: self.font_size_base,
            scale: (self.scale_x, self.scale_y),
            spacing: self.spacing,
            angle: self.angle,
            border: self.outline,
            shadow: self.shadow,
            colors: [
                self.primary_color,
                self.secondary_color,
                self.outline_color,
                self.back_color,
            ],
        }
    }
}
