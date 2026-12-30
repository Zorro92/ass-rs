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

        let (scale_x, scale_y) = style.map_or((100.0, 100.0), OwnedStyle::scale);
        let length = |field: fn(&OwnedStyle) -> f64, without| style.map_or(without, field);

        TextDefaults {
            font_name: default_font_name,
            font_size_base: length(OwnedStyle::font_size, 48.0),
            weight: default_weight,
            italic: default_italic,
            underline: default_underline,
            strikeout: default_strikeout,
            primary_color: default_primary_color,
            secondary_color: default_secondary_color,
            outline_color: default_outline_color,
            back_color: default_back_color,
            outline: length(OwnedStyle::border_width, 2.0),
            shadow: length(OwnedStyle::shadow_offset, 2.0),
            scale_x,
            scale_y,
            spacing: length(OwnedStyle::letter_spacing, 0.0),
            alignment: style.map_or(2, OwnedStyle::numpad_alignment),
            angle: length(OwnedStyle::rotation, 0.0),
            kerning: self.kerning,
            language: self.language,
        }
    }
}

impl TextDefaults<'_> {
    /// The style's ScaleX and ScaleY, in percent.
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

/// A style's Bold, Italic, Underline or StrikeOut field as libass reads it:
/// an integer header value that is on when non-zero (`-1` and `1` alike).
fn style_flag(value: &str) -> bool {
    crate::pipeline::script_res::parse_int_header(value.trim()) != 0
}
