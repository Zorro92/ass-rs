//! The numbers in the fields of a style, read as libass reads them
//! (`process_style`).

use crate::pipeline::script_res::parse_int_header;
use crate::utils::c_atof;

/// A style's Bold, Italic, Underline or StrikeOut field: an integer header
/// value that is on when non-zero (`-1` and `1` alike).
pub(super) fn flag(field: &str) -> bool {
    parse_int_header(field.trim()) != 0
}

/// The colour of a style's field as RGBA. The field is a number (see
/// [`parse_int_header`]) with red in its lowest byte, then green, blue and
/// how transparent the colour is.
pub(super) fn colour(field: &str) -> [u8; 4] {
    let [red, green, blue, alpha] = parse_int_header(field.trim()).to_le_bytes();
    [red, green, blue, 255 - alpha]
}

pub(super) fn not_below_zero(field: &str) -> f64 {
    c_atof(field).max(0.0)
}

/// The place on the numpad (1 to 9) that the number in a style's `Alignment`
/// stands for. Larger numbers go on with its columns in the top row.
pub(super) fn numpad_alignment(number: i32) -> u8 {
    let number = match number {
        i32::MIN => 2,
        number => number.unsigned_abs(),
    };
    let row = number.saturating_sub(1) / 3;
    let column = number.saturating_sub(1) % 3;
    (row.min(2) * 3 + column + 1) as u8
}

#[cfg(test)]
mod tests {
    use super::{colour, flag, not_below_zero, numpad_alignment};

    #[test]
    fn colours_are_numbers() {
        assert_eq!(colour(" &H80123456 "), [0x56, 0x34, 0x12, 0x7f]);
        assert_eq!(colour("255"), [255, 0, 0, 255]);
        assert_eq!(colour(""), [0, 0, 0, 255]);
    }

    #[test]
    fn flags_are_on_unless_zero() {
        assert_eq!(
            [" -1", "1", "0", "yes"].map(flag),
            [true, true, false, false]
        );
    }

    #[test]
    fn sizes_are_not_below_zero() {
        assert_eq!(["2.5x", "-1", ""].map(not_below_zero), [2.5, 0.0, 0.0]);
    }

    #[test]
    fn alignments_are_on_the_numpad() {
        let numbers = [0, 1, 5, 9, 10, 12, -7, i32::MIN];
        assert_eq!(numbers.map(numpad_alignment), [1, 1, 5, 9, 7, 9, 7, 2]);
    }
}
