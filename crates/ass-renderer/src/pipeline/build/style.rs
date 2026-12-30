//! Owned style storage plus ASS colour/alpha parsing for the software pipeline.

#[cfg(feature = "nostd")]
use alloc::{
    format,
    string::{String, ToString},
};
#[cfg(not(feature = "nostd"))]
use std::{
    format,
    string::{String, ToString},
};

use ass_core::parser::Style;

use crate::layout::convert_ssa_alignment;
use crate::pipeline::script_res::parse_int_header;
use crate::pipeline::shaping::{BOLD, REGULAR};

/// Owned style for storing in pipeline
#[derive(Clone)]
pub(super) struct OwnedStyle {
    pub(super) name: String,
    pub(super) fontname: String,
    pub(super) fontsize: String,
    pub(super) primary_colour: String,
    pub(super) secondary_colour: String,
    pub(super) outline_colour: String,
    pub(super) back_colour: String,
    /// 400, or 700 if it is bold.
    pub(super) weight: u16,
    pub(super) italic: String,
    pub(super) underline: String,
    pub(super) strikeout: String,
    pub(super) scale_x: String,
    pub(super) scale_y: String,
    pub(super) spacing: String,
    pub(super) angle: String,
    pub(super) border_style: String,
    pub(super) outline: String,
    pub(super) shadow: String,
    pub(super) alignment: String,
    pub(super) margin_l: String,
    pub(super) margin_r: String,
    pub(super) margin_v: String,
    #[allow(dead_code)] // Text encoding specification - stored for completeness
    encoding: String,
}

impl OwnedStyle {
    /// Copy a `style` whose fields are named by `format`, applying libass's
    /// rules for SSA styles when `ssa`. A style without a field for its scale is
    /// drawn at 100 percent.
    pub(super) fn from_style(style: &Style, format: Option<&[&str]>, ssa: bool) -> Self {
        let scale = |name: &str, field: &str| {
            let is_named = |format: &[&str]| format.iter().any(|f| f.eq_ignore_ascii_case(name));
            let percent = if format.is_none_or(is_named) {
                field
            } else {
                "100"
            };
            percent.to_string()
        };
        let mut owned = Self {
            name: style.name.to_string(),
            fontname: style.fontname.to_string(),
            fontsize: style.fontsize.to_string(),
            primary_colour: style.primary_colour.to_string(),
            secondary_colour: style.secondary_colour.to_string(),
            outline_colour: style.outline_colour.to_string(),
            back_colour: style.back_colour.to_string(),
            weight: if style_flag(style.bold) {
                BOLD
            } else {
                REGULAR
            },
            italic: style.italic.to_string(),
            underline: style.underline.to_string(),
            strikeout: style.strikeout.to_string(),
            scale_x: scale("ScaleX", style.scale_x),
            scale_y: scale("ScaleY", style.scale_y),
            spacing: style.spacing.to_string(),
            angle: style.angle.to_string(),
            border_style: style.border_style.to_string(),
            outline: style.outline.to_string(),
            shadow: style.shadow.to_string(),
            alignment: style.alignment.to_string(),
            margin_l: style.margin_l.to_string(),
            margin_r: style.margin_r.to_string(),
            margin_v: style.margin_v.to_string(),
            encoding: style.encoding.to_string(),
        };
        if ssa {
            owned.apply_ssa_rules(style.alpha_level);
        }
        owned
    }

    /// The style `Default` of a script that has none, as libass has it.
    pub(super) fn built_in() -> Self {
        Self {
            name: "Default".into(),
            fontname: "Arial".into(),
            fontsize: "18".into(),
            primary_colour: "&H00FFFFFF".into(),
            secondary_colour: "&H00FFFF00".into(),
            outline_colour: "&H00000000".into(),
            back_colour: "&H80000000".into(),
            weight: 200,
            italic: "0".into(),
            underline: "0".into(),
            strikeout: "0".into(),
            scale_x: "100".into(),
            scale_y: "100".into(),
            spacing: "0".into(),
            angle: "0".into(),
            border_style: "1".into(),
            outline: "2".into(),
            shadow: "3".into(),
            alignment: "2".into(),
            margin_l: "20".into(),
            margin_r: "20".into(),
            margin_v: "20".into(),
            encoding: "0".into(),
        }
    }

    /// libass's reading of an SSA style: the border takes the back colour,
    /// `AlphaLevel` (clamped to 0-255) is the alpha of the primary, secondary
    /// and border colours and the back colour's alpha is 0x80, and
    /// `Alignment` is an SSA number, with 8 read as 3 and 4 as 11.
    fn apply_ssa_rules(&mut self, alpha_level: Option<&str>) {
        let front = alpha_level.map_or(0, parse_int_header).clamp(0, 255);
        let front = u8::try_from(front).unwrap_or(u8::MAX);
        self.outline_colour.clone_from(&self.back_colour);
        for colour in [
            &mut self.primary_colour,
            &mut self.secondary_colour,
            &mut self.outline_colour,
        ] {
            *colour = with_ass_alpha(colour, front);
        }
        self.back_colour = with_ass_alpha(&self.back_colour, 0x80);
        let alignment = match parse_int_header(self.alignment.trim()) {
            8 => 3,
            4 => 11,
            other => other & 15,
        };
        self.alignment =
            convert_ssa_alignment(u8::try_from(alignment).unwrap_or_default()).to_string();
    }
}

/// A style's Bold, Italic, Underline or StrikeOut field as libass reads it:
/// an integer header value that is on when non-zero (`-1` and `1` alike).
pub(super) fn style_flag(value: &str) -> bool {
    parse_int_header(value.trim()) != 0
}

/// `colour` (`&H[AA]BBGGRR`) with its ASS alpha (0 opaque) set to `alpha`.
fn with_ass_alpha(colour: &str, alpha: u8) -> String {
    let [r, g, b, _] = super::SoftwarePipeline::parse_ass_color(colour);
    format!("&H{alpha:02X}{b:02X}{g:02X}{r:02X}")
}

impl super::SoftwarePipeline {
    /// The colour of a style's field as RGBA. The field is a number (see
    /// [`parse_int_header`]) with red in its lowest byte, then green, blue and
    /// how transparent the colour is.
    pub(super) fn parse_ass_color(color: &str) -> [u8; 4] {
        let [red, green, blue, alpha] = parse_int_header(color.trim()).to_le_bytes();
        [red, green, blue, 255 - alpha]
    }

    /// Parse alpha from ASS format
    #[allow(dead_code)] // Utility for parsing ASS alpha values
    fn parse_ass_alpha(alpha: &str) -> u8 {
        if let Some(hex) = alpha.strip_prefix("&H") {
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                // ASS alpha is inverted (00 = opaque, FF = transparent)
                return 255 - value;
            }
        }
        255 // Default opaque
    }
}
