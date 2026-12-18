//! Family names stored in legacy-encoded Windows name records, which fontdb
//! does not read, so fonts named only there can still be matched by name.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};

use fontdb::{Database as FontDatabase, FaceInfo};
use ttf_parser::{Face, PlatformId};

use super::encodings::decode_name;

/// Whether `name` is one of the face's legacy-encoded family names. Only faces
/// whose PostScript name is not ASCII are read: PostScript names are ASCII,
/// so a face whose name fontdb read wrongly from legacy bytes shows that.
pub(super) fn has_legacy_name(db: &FontDatabase, face: &FaceInfo, name: &str) -> bool {
    !face.post_script_name.is_ascii()
        && db
            .with_face_data(face.id, |data, index| {
                ttf_parser::Face::parse(data, index).is_ok_and(|face| {
                    legacy_names(&face)
                        .iter()
                        .any(|legacy| legacy.eq_ignore_ascii_case(name))
                })
            })
            .unwrap_or(false)
}

/// Family and full names stored in Windows name records under a legacy
/// encoding, which fontdb does not read. Such records hold either UTF-16 or
/// the raw legacy bytes, so both readings are returned.
pub(super) fn legacy_names(face: &Face<'_>) -> Vec<String> {
    const FAMILY: u16 = 1;
    const FULL_NAME: u16 = 4;
    face.names()
        .into_iter()
        .filter(|name| {
            name.platform_id == PlatformId::Windows
                && (2..=6).contains(&name.encoding_id)
                && matches!(name.name_id, FAMILY | FULL_NAME)
        })
        .flat_map(|name| [utf16(name.name), decode_name(name.encoding_id, name.name)])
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
    use super::legacy_names;
    use ttf_parser::Face;

    #[test]
    fn legacy_name_records_are_read_both_ways() {
        let names = [
            (3, 2, 1, &[0x9E, 0x97, 0x6D, 0x41][..]),
            (3, 4, 4, &[0xA4, 0xE5, 0xB9, 0xA9][..]),
            (3, 1, 1, &[0, b'P'][..]),
            (3, 2, 2, &[0x9E, 0x97][..]),
            (3, 2, 1, &[0x9E][..]),
        ];
        let font = build(1, &[], &names);
        let found = legacy_names(&Face::parse(&font, 0).expect("font"));
        assert!(found.iter().any(|name| name == "麗流"), "{found:?}");
        assert!(found.iter().any(|name| name == "文鼎"), "{found:?}");
        assert!(
            !found.iter().any(|name| name == "P" || name == "麗"),
            "{found:?}"
        );
    }

    #[test]
    fn families_named_only_in_legacy_records_are_found() {
        let utf16 = [0x9E, 0x97, 0x6D, 0x41];
        let garbled = [0x97, 0xED, 0x97, 0xAC];
        let mut db = fontdb::Database::new();
        db.load_font_data(build(2, &[], &[(1, 0, 1, b"Other"), (1, 0, 6, b"Other")]));
        db.load_font_data(build(
            2,
            &[],
            &[(1, 0, 1, &garbled), (1, 0, 6, &garbled), (3, 2, 1, &utf16)],
        ));
        db.load_font_data(build(
            2,
            &[],
            &[(1, 0, 1, b"Zed"), (1, 0, 6, b"Zed"), (3, 2, 4, &utf16[..2])],
        ));
        let ids: Vec<_> = db.faces().map(|face| face.id).collect();
        assert_eq!(
            super::super::find_font(&db, "麗流", false, false).ok(),
            Some(ids[1])
        );
        assert_eq!(
            super::super::find_font(&db, "麗", false, false).ok(),
            Some(ids[0])
        );
    }
}
