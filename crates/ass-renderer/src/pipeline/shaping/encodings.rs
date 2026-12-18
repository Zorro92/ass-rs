//! Legacy East Asian encodings of Windows font character maps and name
//! records: Shift-JIS, GBK, Big5 and Wansung (Windows encoding ids 2 to 5).

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};

/// The code `ch` has in the character map of Windows encoding `encoding_id`.
/// The bytes of a multibyte code are packed big-endian, as cmap tables index
/// them. Returns `None` when the encoding has no code for `ch`, or for Johab
/// (id 6), which is not supported. Other ids map characters unchanged.
pub(super) fn legacy_code(encoding_id: u16, ch: char) -> Option<u32> {
    match encoding_id {
        2..=6 => encode(encoding_id, ch),
        _ => Some(u32::from(ch)),
    }
}

#[cfg(feature = "legacy-encodings")]
fn encoding(encoding_id: u16) -> Option<&'static encoding_rs::Encoding> {
    match encoding_id {
        2 => Some(encoding_rs::SHIFT_JIS),
        3 => Some(encoding_rs::GBK),
        4 => Some(encoding_rs::BIG5),
        5 => Some(encoding_rs::EUC_KR),
        _ => None,
    }
}

#[cfg(feature = "legacy-encodings")]
fn encode(encoding_id: u16, ch: char) -> Option<u32> {
    let mut buffer = [0u8; 4];
    let (bytes, _, unmappable) = encoding(encoding_id)?.encode(ch.encode_utf8(&mut buffer));
    (!unmappable).then(|| {
        bytes
            .iter()
            .fold(0, |code, &byte| code << 8 | u32::from(byte))
    })
}

/// Decode a name record of Windows encoding `encoding_id` stored as raw
/// legacy bytes, skipping the zero bytes some fonts pad them with.
#[cfg(feature = "legacy-encodings")]
pub(super) fn decode_name(encoding_id: u16, bytes: &[u8]) -> Option<String> {
    let bytes: Vec<u8> = bytes.iter().copied().filter(|&byte| byte != 0).collect();
    encoding(encoding_id)?
        .decode_without_bom_handling_and_without_replacement(&bytes)
        .map(|text| String::from(text.as_ref()))
}

#[cfg(not(feature = "legacy-encodings"))]
fn encode(_: u16, _: char) -> Option<u32> {
    None
}

/// Decode a legacy name record; unsupported without `legacy-encodings`.
#[cfg(not(feature = "legacy-encodings"))]
pub(super) fn decode_name(_: u16, _: &[u8]) -> Option<String> {
    None
}

#[cfg(all(test, feature = "legacy-encodings"))]
mod tests {
    use super::{decode_name, legacy_code};

    #[test]
    fn characters_get_their_legacy_codes() {
        assert_eq!(legacy_code(2, '麗'), Some(0x97ED));
        assert_eq!(legacy_code(4, '文'), Some(0xA4E5));
        assert_eq!(legacy_code(3, '中'), Some(0xD6D0));
        assert_eq!(legacy_code(5, '한'), Some(0xC7D1));
        assert_eq!(legacy_code(2, 'A'), Some(0x41));
    }

    #[test]
    fn unmappable_and_unsupported_characters_have_no_code() {
        assert_eq!(legacy_code(2, 'ש'), None);
        assert_eq!(legacy_code(6, 'A'), None);
        assert_eq!(legacy_code(7, 'A'), Some(0x41));
    }

    #[test]
    fn legacy_names_are_decoded() {
        let big5 = [0xA4, 0xE5, 0xB9, 0xA9];
        assert_eq!(decode_name(4, &big5).as_deref(), Some("文鼎"));
        assert_eq!(decode_name(2, &[0, 0x97, 0, 0xED]).as_deref(), Some("麗"));
        assert_eq!(decode_name(2, &[0x81]), None);
        assert_eq!(decode_name(9, &big5), None);
    }
}
