//! Style-derived defaults (font, size, colours, formatting) resolved once per
//! event for the software pipeline.

use super::super::OwnedStyle;
use super::types::TextDefaults;
use crate::pipeline::shaping::{BOLD, REGULAR};
use crate::pipeline::tag_processor::StyleValues;

impl super::super::SoftwarePipeline {
    /// Resolve the style-derived defaults (font, size, colours, and formatting)
    /// shared by every segment of the event.
    pub(in super::super) fn resolve_text_defaults<'a>(
        &self,
        style: Option<&'a OwnedStyle>,
    ) -> TextDefaults<'a> {
        // Get base style properties
        let default_font_name = style.map(|s| s.fontname.as_ref()).unwrap_or("Arial");
        let default_font_size_base = style
            .map(|s| s.fontsize.parse::<f32>().unwrap_or(48.0))
            .unwrap_or(48.0);
        let flag = |field: fn(&OwnedStyle) -> &str| style.is_some_and(|s| style_flag(field(s)));
        let default_weight = if flag(|s| &s.bold) { BOLD } else { REGULAR };
        let default_italic = flag(|s| &s.italic);
        let default_underline = flag(|s| &s.underline);
        let default_strikeout = flag(|s| &s.strikeout);

        // Parse style colors
        let default_primary_color = style
            .map(|s| Self::parse_ass_color(&s.primary_colour))
            .unwrap_or([255, 255, 255, 255]);
        let default_secondary_color = style
            .map(|s| Self::parse_ass_color(&s.secondary_colour))
            .unwrap_or([255, 0, 0, 255]);
        let default_outline_color = style
            .map(|s| Self::parse_ass_color(&s.outline_colour))
            .unwrap_or([0, 0, 0, 255]);
        let default_back_color = style
            .map(|s| Self::parse_ass_color(&s.back_colour))
            .unwrap_or([0, 0, 0, 128]);

        // Style border and shadow in script units; the effects builder scales
        // them per axis (see `border_scale`).
        let default_outline = style
            .map(|s| s.outline.parse::<f32>().unwrap_or(2.0))
            .unwrap_or(2.0);
        let default_shadow = style
            .map(|s| s.shadow.parse::<f32>().unwrap_or(2.0))
            .unwrap_or(2.0);
        let default_scale_x = style
            .map(|s| s.scale_x.parse::<f32>().unwrap_or(100.0))
            .unwrap_or(100.0);
        let default_scale_y = style
            .map(|s| s.scale_y.parse::<f32>().unwrap_or(100.0))
            .unwrap_or(100.0);
        let default_spacing = style
            .map(|s| s.spacing.parse::<f32>().unwrap_or(0.0))
            .unwrap_or(0.0);
        let default_angle = style
            .map(|s| s.angle.trim().parse::<f32>().unwrap_or(0.0))
            .unwrap_or(0.0);
        let default_alignment = style
            .map(|s| s.alignment.parse::<u8>().unwrap_or(2))
            .unwrap_or(2);

        TextDefaults {
            font_name: default_font_name,
            font_size_base: default_font_size_base,
            weight: default_weight,
            italic: default_italic,
            underline: default_underline,
            strikeout: default_strikeout,
            primary_color: default_primary_color,
            secondary_color: default_secondary_color,
            outline_color: default_outline_color,
            back_color: default_back_color,
            outline: default_outline,
            shadow: default_shadow,
            scale_x: default_scale_x,
            scale_y: default_scale_y,
            spacing: default_spacing,
            alignment: default_alignment,
            angle: default_angle,
            kerning: self.kerning,
            language: self.language,
        }
    }
}

impl TextDefaults<'_> {
    /// The style's ScaleX and ScaleY, in percent.
    pub(super) fn scale(&self) -> (f32, f32) {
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

/// A style's Bold, Italic, Underline or StrikeOut field as libass reads it:
/// an integer header value that is on when non-zero (`-1` and `1` alike).
fn style_flag(value: &str) -> bool {
    crate::pipeline::script_res::parse_int_header(value.trim()) != 0
}
