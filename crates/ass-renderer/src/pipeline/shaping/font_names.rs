//! The names in the `name` table of a font.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};

use read_fonts::tables::name::NameRecord;
use read_fonts::types::NameId;
use read_fonts::TableProvider;

use super::encodings::decode_name;

/// The platforms that names are for.
const MACINTOSH: u16 = 1;
const WINDOWS: u16 = 3;

/// American English on Windows.
const ENGLISH: u16 = 0x0409;

/// The names `id` of `font` with their bytes.
fn names<'a>(
    font: &impl TableProvider<'a>,
    id: NameId,
) -> impl Iterator<Item = (&'a NameRecord, &'a [u8])> {
    let table = font.name().ok();
    let found = table.map(|table| {
        let strings = table.string_data().as_bytes();
        let records = table.name_record().iter();
        records.filter_map(move |record| {
            let start = record.string_offset().to_u32() as usize;
            let bytes = strings.get(start..start + usize::from(record.length()))?;
            (record.name_id() == id).then_some((record, bytes))
        })
    });
    found.into_iter().flatten()
}

/// The name `id` of `font` in Unicode, in English if it has that.
pub(super) fn unicode_name<'a>(font: &impl TableProvider<'a>, id: NameId) -> Option<String> {
    let mut found = None;
    for (record, bytes) in names(font, id) {
        let Some(name) = unicode(record, bytes) else {
            continue;
        };
        if record.platform_id() == WINDOWS && record.language_id() == ENGLISH {
            return Some(name);
        }
        found = found.or(Some(name));
    }
    found
}

/// The names `id` of `font` that are Unicode or ASCII.
pub(super) fn plain_names<'a>(font: &impl TableProvider<'a>, id: NameId) -> Vec<String> {
    let plain = |(record, bytes): (&NameRecord, &[u8])| {
        let is_ascii = record.platform_id() == MACINTOSH && bytes.is_ascii();
        let ascii = || String::from_utf8_lossy(bytes).into_owned();
        unicode(record, bytes).or_else(|| is_ascii.then(ascii))
    };
    names(font, id).filter_map(plain).collect()
}

/// The name of `record`, if it is in Unicode.
fn unicode(record: &NameRecord, bytes: &[u8]) -> Option<String> {
    record.is_unicode().then(|| utf16(bytes)).flatten()
}

/// The names `id` in Windows name records. Records in a legacy encoding hold
/// either UTF-16 or the raw legacy bytes, so both readings are returned.
pub(super) fn windows_names<'a>(font: &impl TableProvider<'a>, id: NameId) -> Vec<String> {
    names(font, id)
        .filter(|(record, _)| record.platform_id() == WINDOWS)
        .flat_map(|(record, bytes)| {
            let encoding = record.encoding_id();
            let is_legacy = (2..=6).contains(&encoding);
            let legacy = is_legacy.then(|| decode_name(encoding, bytes)).flatten();
            [utf16(bytes), legacy]
        })
        .flatten()
        .collect()
}

fn utf16(bytes: &[u8]) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::super::test_font::build;
    use super::{unicode_name, windows_names};
    use read_fonts::types::NameId;
    use read_fonts::FontRef;

    #[test]
    fn legacy_name_records_are_read_both_ways() {
        let names = [
            (3, 2, 1, &[0x9E, 0x97, 0x6D, 0x41][..]),
            (3, 4, 4, &[0xA4, 0xE5, 0xB9, 0xA9][..]),
            (3, 1, 1, &[0, b'P'][..]),
            (1, 0, 1, b"Mac"),
            (3, 2, 2, &[0x9E, 0x97][..]),
            (3, 2, 1, &[0x9E][..]),
        ];
        let font = build(1, &[], &names);
        let font = FontRef::new(&font).expect("font");
        let families = windows_names(&font, NameId::FAMILY_NAME);
        let is_family = |name: &str| families.iter().any(|family| family == name);
        assert!(is_family("麗流") && is_family("P"), "{families:?}");
        assert!(!is_family("Mac") && !is_family("麗"), "{families:?}");
        let full_names = windows_names(&font, NameId::FULL_NAME);
        assert!(full_names.iter().any(|name| name == "文鼎"));
    }

    #[test]
    fn the_english_one_of_the_names_in_unicode_is_taken() {
        let names = [
            (1, 0, 1, &b"Mac"[..]),
            (3, 2, 1, &[0, b'L'][..]),
            (0, 3, 1, &[0, b'F'][..]),
            (3, 1, 1, &[0, b'S'][..]),
        ];
        let mut font = build(1, &[], &names);
        let name = |font: &[u8]| unicode_name(&FontRef::new(font).expect("font"), NameId::new(1));
        assert_eq!(name(&font).as_deref(), Some("F"));
        let last = [0, 3, 0, 1, 0, 0, 0, 1];
        let place = font.windows(8).position(|bytes| bytes == last);
        let place = place.expect("record") + 4;
        font[place..place + 2].copy_from_slice(&[4, 9]);
        assert_eq!(name(&font).as_deref(), Some("S"));
    }
}
