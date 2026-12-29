//! Parser for the value of the `\alpha` and `\1a`-`\4a` override tags.

use super::parse::strip_to_ampersand_hex;

/// Parse alpha arguments from ASS alpha tags into an opacity (255 opaque).
pub fn parse_alpha(args: &str) -> Option<u8> {
    let hex = strip_to_ampersand_hex(args)
        .trim_start_matches("&H")
        .trim_start_matches("&h")
        .trim_end_matches('&');
    u8::from_str_radix(hex, 16)
        .ok()
        .map(|ass_alpha| 255 - ass_alpha)
}
