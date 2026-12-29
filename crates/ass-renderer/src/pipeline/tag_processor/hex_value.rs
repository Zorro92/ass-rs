//! Parser for the hexadecimal values of the colour and alpha override tags.
//!
//! Like libass, an alpha is read as a hexadecimal 32-bit number, and only
//! its low byte is the alpha, so `&H1FF&` is the same as `&HFF&`. `\t` moves
//! the full number, so an animation past `FF` wraps around. A colour is the
//! same kind of number read as `BBGGRR`, so `&0000FF&` and `&HFF&` are red.

use super::parse::strip_to_ampersand_hex;

/// Read the hexadecimal number of a colour or alpha tag the way libass
/// does: optional sign, optional `0x`, then hex digits, clamped to the
/// `i32` range. `None` when there is no number.
pub(super) fn parse_tag_hex(args: &str) -> Option<i32> {
    let text = strip_to_ampersand_hex(args)
        .trim_start_matches(['&', 'H', 'h'])
        .trim_start();
    let (negative, unsigned) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let prefixed = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"));
    let digits = prefixed.unwrap_or(unsigned);
    let mut value: i64 = 0;
    let mut has_digits = prefixed.is_some();
    for digit in digits.chars().map_while(|c| c.to_digit(16)) {
        value = value.saturating_mul(16).saturating_add(i64::from(digit));
        has_digits = true;
    }
    has_digits.then(|| {
        let signed = if negative { -value } else { value };
        i32::try_from(signed).unwrap_or(if negative { i32::MIN } else { i32::MAX })
    })
}

/// Parse the value of an alpha tag into an ASS alpha (255 transparent).
pub fn parse_ass_alpha(args: &str) -> Option<i32> {
    parse_tag_hex(args)
}

/// Turn an ASS alpha (255 transparent) of any size into an opacity (255
/// opaque), keeping only its low byte.
#[must_use]
pub fn ass_alpha_to_opacity(ass_alpha: i32) -> u8 {
    255 - ass_alpha.to_le_bytes()[0]
}

/// Parse the value of a colour tag into RGBA bytes, the alpha byte being
/// the number's top byte as in `&HAABBGGRR&`. Like libass, the number is
/// clamped first, so a top byte above `7F` gives `0x7FFFFFFF`.
pub fn parse_color(args: &str) -> Option<[u8; 4]> {
    parse_tag_hex(args).map(i32::to_le_bytes)
}

/// Parse alpha arguments from ASS alpha tags into an opacity (255 opaque).
pub fn parse_alpha(args: &str) -> Option<u8> {
    parse_ass_alpha(args).map(ass_alpha_to_opacity)
}

#[cfg(test)]
mod tests {
    use super::{parse_alpha, parse_ass_alpha, parse_color};

    #[test]
    fn reads_values_like_libass() {
        assert_eq!(parse_ass_alpha("&H80&"), Some(0x80));
        assert_eq!(parse_ass_alpha("1FF"), Some(0x1FF));
        assert_eq!(parse_ass_alpha("&H-1&"), Some(-1));
        assert_eq!(parse_ass_alpha("&H0x10&"), Some(0x10));
        assert_eq!(parse_ass_alpha("&H0xZ&"), Some(0));
        assert_eq!(parse_ass_alpha("&HFFFFFFFFFFFF&"), Some(i32::MAX));
        assert_eq!(parse_ass_alpha("-FFFFFFFFFFFF"), Some(i32::MIN));
        assert_eq!(parse_ass_alpha("&HZZ&"), None);
    }

    #[test]
    fn keeps_the_low_byte() {
        assert_eq!(parse_alpha("&H1FF&"), Some(0));
        assert_eq!(parse_alpha("&H-1&"), Some(0));
        assert_eq!(parse_alpha("&H00&"), Some(255));
    }

    #[test]
    fn reads_colours_of_any_length() {
        assert_eq!(parse_color("&H0000FF&"), Some([255, 0, 0, 0]));
        assert_eq!(parse_color("&FF0000&"), Some([0, 0, 255, 0]));
        assert_eq!(parse_color("&HFF&"), Some([255, 0, 0, 0]));
        assert_eq!(parse_color("&H7FFF0000&"), Some([0, 0, 255, 0x7F]));
        assert_eq!(parse_color("&H80FF0000&"), Some([255, 255, 255, 0x7F]));
        assert_eq!(parse_color("&Hxyz&"), None);
    }
}
