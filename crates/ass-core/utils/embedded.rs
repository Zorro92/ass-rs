//! Decoding of the files embedded in `[Fonts]` and `[Graphics]` sections.

#[cfg(not(feature = "std"))]
use alloc::{string::ToString, vec::Vec};
#[cfg(feature = "std")]
use std::{string::ToString, vec::Vec};

use super::CoreError;

/// Decode the data lines of an embedded font or graphic.
///
/// The encoding holds three bytes in four characters, six bits each, from `!`
/// (0) to `` ` `` (63). Unlike real uuencoding (see
/// [`decode_uu_data`](super::decode_uu_data)) its lines have no length, and
/// the groups run on from one line to the next. A last group of two or three
/// characters holds one or two bytes.
///
/// # Example
///
/// ```rust
/// # use ass_core::utils::decode_embedded_data;
/// let decoded = decode_embedded_data(["1W&U", "1W"].into_iter())?;
/// assert_eq!(decoded, b"CatC");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// Returns an error if a single character is left over, which cannot hold a
/// byte: the data is incomplete.
pub fn decode_embedded_data<'a, I>(lines: I) -> Result<Vec<u8>, CoreError>
where
    I: Iterator<Item = &'a str>,
{
    let mut decoded = Vec::new();
    let mut group = [0; 4];
    let mut filled = 0;
    for byte in lines.flat_map(|line| line.trim().bytes()) {
        group[filled] = byte.wrapping_sub(b'!') & 63;
        filled += 1;
        if filled == group.len() {
            decoded.extend(group_bytes(group));
            filled = 0;
        }
    }
    if filled == 1 {
        return Err(CoreError::Validation(
            "embedded data ends within a byte".to_string(),
        ));
    }
    group[filled..].fill(0);
    let left = group_bytes(group)
        .into_iter()
        .take(filled.saturating_sub(1));
    decoded.extend(left);
    Ok(decoded)
}

/// The three bytes of four six-bit values.
const fn group_bytes([a, b, c, d]: [u8; 4]) -> [u8; 3] {
    [a << 2 | b >> 4, b << 4 | c >> 2, c << 6 | d]
}
