//! The styles of a script, read once for all of its events.

#[cfg(feature = "nostd")]
use alloc::string::{String, ToString};

use ass_core::parser::Style;
use ass_core::Spans;

use super::style_numbers::{colour, flag, not_below_zero, numpad_alignment};
use crate::layout::convert_ssa_alignment;
use crate::pipeline::script_res::parse_int_header;
use crate::pipeline::tag_processor::Boldness;
use crate::utils::c_atof;

/// A style with the numbers in its fields as libass reads them
/// (`process_style`). Colours are RGBA.
pub(super) struct OwnedStyle {
    pub(super) name: String,
    pub(super) fontname: String,
    /// The font size, which is drawn as large below zero as above. At a size of
    /// zero the font says how large its text is.
    pub(super) font_size: f64,
    pub(super) primary_colour: [u8; 4],
    pub(super) secondary_colour: [u8; 4],
    pub(super) outline_colour: [u8; 4],
    pub(super) back_colour: [u8; 4],
    pub(super) bold: Boldness,
    pub(super) italic: bool,
    pub(super) underline: bool,
    pub(super) strikeout: bool,
    /// `ScaleX` and `ScaleY`, 1 for 100 percent.
    pub(super) scale: (f64, f64),
    pub(super) letter_spacing: f64,
    /// The style's Angle in degrees.
    pub(super) rotation: f64,
    /// 3 for opaque boxes, 4 for a box behind the event, else an outline.
    pub(super) border_style: i32,
    pub(super) border_width: f64,
    pub(super) shadow_offset: f64,
    /// The place on the numpad, see [`numpad_alignment`].
    pub(super) alignment: u8,
    pub(super) margin_l: i32,
    pub(super) margin_r: i32,
    pub(super) margin_v: i32,
    /// The character set the style is for, of which only -1 has a meaning.
    pub(super) encoding: i32,
}

impl OwnedStyle {
    /// Read a `style` of the script `source`, applying libass's rules for SSA
    /// styles when `ssa`. A style that has no field for its scale, not even an
    /// empty one, is drawn at 100 percent.
    pub(super) fn from_style(style: &Style, source: Spans, ssa: bool) -> Self {
        let scale = |field: &str| {
            let is_missing = field.is_empty() && !source.validate_span(field);
            not_below_zero(if is_missing { "100" } else { field }) / 100.0
        };
        let mut owned = Self {
            name: style.name.to_string(),
            fontname: style.fontname.to_string(),
            font_size: c_atof(style.fontsize),
            primary_colour: colour(style.primary_colour),
            secondary_colour: colour(style.secondary_colour),
            outline_colour: colour(style.outline_colour),
            back_colour: colour(style.back_colour),
            bold: Boldness::of_style(flag(style.bold)),
            italic: flag(style.italic),
            underline: flag(style.underline),
            strikeout: flag(style.strikeout),
            scale: (scale(style.scale_x), scale(style.scale_y)),
            letter_spacing: not_below_zero(style.spacing),
            rotation: c_atof(style.angle),
            border_style: parse_int_header(style.border_style.trim()),
            border_width: not_below_zero(style.outline),
            shadow_offset: not_below_zero(style.shadow),
            alignment: numpad_alignment(parse_int_header(style.alignment.trim())),
            margin_l: parse_int_header(style.margin_l),
            margin_r: parse_int_header(style.margin_r),
            margin_v: parse_int_header(style.margin_v),
            encoding: parse_int_header(style.encoding.trim()),
        };
        if ssa {
            owned.apply_ssa_rules(style);
        }
        owned
    }

    /// The style `Default` of a script that has none, as libass has it.
    pub(super) fn built_in() -> Self {
        Self {
            name: "Default".into(),
            fontname: "Arial".into(),
            font_size: 18.0,
            primary_colour: [255; 4],
            secondary_colour: [0, 255, 255, 255],
            outline_colour: [0, 0, 0, 255],
            back_colour: [0, 0, 0, 127],
            bold: Boldness::BUILT_IN,
            italic: false,
            underline: false,
            strikeout: false,
            scale: (1.0, 1.0),
            letter_spacing: 0.0,
            rotation: 0.0,
            border_style: 1,
            border_width: 2.0,
            shadow_offset: 3.0,
            alignment: 2,
            margin_l: 20,
            margin_r: 20,
            margin_v: 20,
            encoding: 0,
        }
    }

    /// libass's reading of an SSA `style`: the border takes the back colour,
    /// `AlphaLevel` (clamped to 0-255) is the alpha of the primary, secondary
    /// and border colours and the back colour's alpha is 0x80, and
    /// `Alignment` is an SSA number, with 8 read as 3 and 4 as 11.
    fn apply_ssa_rules(&mut self, style: &Style) {
        let front = style.alpha_level.map_or(0, parse_int_header).clamp(0, 255);
        let front = u8::try_from(front).unwrap_or(u8::MAX);
        self.outline_colour = self.back_colour;
        for colour in [
            &mut self.primary_colour,
            &mut self.secondary_colour,
            &mut self.outline_colour,
        ] {
            colour[3] = 255 - front;
        }
        self.back_colour[3] = 255 - 0x80;
        let alignment = match parse_int_header(style.alignment.trim()) {
            8 => 3,
            4 => 11,
            other => other & 15,
        };
        let alignment = convert_ssa_alignment(u8::try_from(alignment).unwrap_or_default());
        self.alignment = numpad_alignment(alignment.into());
    }
}
