//! The numbers in the fields of a style, read as libass reads them
//! (`process_style`).

use super::OwnedStyle;
use crate::pipeline::script_res::parse_int_header;
use crate::utils::c_atof;

/// The font size of a style without one, in script pixels.
const DEFAULT_SIZE: f32 = 48.0;

impl OwnedStyle {
    /// The font size, which is drawn as large below zero as above. At a size of
    /// zero libass still draws the text, in small letters.
    pub(super) fn font_size(&self) -> f32 {
        match c_atof(&self.fontsize) as f32 {
            0.0 => DEFAULT_SIZE,
            size => size,
        }
    }

    /// `ScaleX` and `ScaleY` in percent.
    pub(super) fn scale(&self) -> (f32, f32) {
        let percent = |field: &str| match field.trim() {
            "" => 100.0,
            field => not_below_zero(field),
        };
        (percent(&self.scale_x), percent(&self.scale_y))
    }

    pub(super) fn letter_spacing(&self) -> f32 {
        not_below_zero(&self.spacing)
    }

    pub(super) fn border_width(&self) -> f32 {
        not_below_zero(&self.outline)
    }

    pub(super) fn shadow_offset(&self) -> f32 {
        not_below_zero(&self.shadow)
    }

    /// The style's Angle in degrees.
    pub(super) fn rotation(&self) -> f32 {
        c_atof(&self.angle) as f32
    }

    /// The place on the numpad (1 to 9) that `Alignment` stands for. Larger
    /// numbers go on with its columns in the top row.
    pub(super) fn numpad_alignment(&self) -> u8 {
        let number = match parse_int_header(self.alignment.trim()) {
            i32::MIN => 2,
            number => number.unsigned_abs(),
        };
        let row = number.saturating_sub(1) / 3;
        let column = number.saturating_sub(1) % 3;
        (row.min(2) * 3 + column + 1) as u8
    }
}

fn not_below_zero(field: &str) -> f32 {
    (c_atof(field) as f32).max(0.0)
}
