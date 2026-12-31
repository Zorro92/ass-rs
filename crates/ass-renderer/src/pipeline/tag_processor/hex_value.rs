//! Parser for the hexadecimal values of the colour and alpha override tags.
//!
//! Like libass, an alpha is read as a hexadecimal 32-bit number, and only
//! its low byte is the alpha, so `&H1FF&` is the same as `&HFF&`. `\t` moves
//! the full number, so an animation past `FF` wraps around. A colour is the
//! same kind of number read as `BBGGRR`, so `&0000FF&` and `&HFF&` are red.

/// Read the hexadecimal number of a colour or alpha tag the way libass
/// does: any `&` and `H`, then an optional sign, an optional `0x` and hex
/// digits, clamped to the `i32` range. 0 when there is no number.
#[must_use]
pub fn parse_ass_alpha(args: &str) -> i32 {
    let text = args.trim_start_matches(['&', 'H']).trim_start();
    let (negative, unsigned) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let digits = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"))
        .unwrap_or(unsigned);
    let magnitude = digits
        .bytes()
        .map_while(|digit| char::from(digit).to_digit(16))
        .fold(0_i64, |value, digit| {
            value.saturating_mul(16).saturating_add(i64::from(digit))
        });
    let value = if negative { -magnitude } else { magnitude };
    i32::try_from(value).unwrap_or(if negative { i32::MIN } else { i32::MAX })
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
#[must_use]
pub fn parse_color(args: &str) -> [u8; 4] {
    parse_ass_alpha(args).to_le_bytes()
}

/// Parse alpha arguments from ASS alpha tags into an opacity (255 opaque).
#[must_use]
pub fn parse_alpha(args: &str) -> u8 {
    ass_alpha_to_opacity(parse_ass_alpha(args))
}

#[cfg(test)]
mod tests {
    use super::{parse_alpha, parse_ass_alpha, parse_color};

    #[test]
    fn reads_values_like_libass() {
        assert_eq!(parse_ass_alpha("&H80&"), 0x80);
        assert_eq!(parse_ass_alpha("1FF"), 0x1FF);
        assert_eq!(parse_ass_alpha("&H-1&"), -1);
        assert_eq!(parse_ass_alpha("&H0x10&"), 0x10);
        assert_eq!(parse_ass_alpha("&H0xZ&"), 0);
        assert_eq!(parse_ass_alpha("&HFFFFFFFFFFFF&"), i32::MAX);
        assert_eq!(parse_ass_alpha("-FFFFFFFFFFFF"), i32::MIN);
        assert_eq!(parse_ass_alpha("&HZZ&"), 0);
        assert_eq!(parse_ass_alpha("H&H20&"), 0x20);
        assert_eq!(parse_ass_alpha("&h20&"), 0);
    }

    #[test]
    fn keeps_the_low_byte() {
        assert_eq!(parse_alpha("&H1FF&"), 0);
        assert_eq!(parse_alpha("&H-1&"), 0);
        assert_eq!(parse_alpha("&H00&"), 255);
    }

    #[test]
    fn reads_colours_of_any_length() {
        assert_eq!(parse_color("&H0000FF&"), [255, 0, 0, 0]);
        assert_eq!(parse_color("&FF0000&"), [0, 0, 255, 0]);
        assert_eq!(parse_color("&HFF&"), [255, 0, 0, 0]);
        assert_eq!(parse_color("&H7FFF0000&"), [0, 0, 255, 0x7F]);
        assert_eq!(parse_color("&H80FF0000&"), [255, 255, 255, 0x7F]);
        assert_eq!(parse_color("&Hxyz&"), [0; 4]);
    }
}
