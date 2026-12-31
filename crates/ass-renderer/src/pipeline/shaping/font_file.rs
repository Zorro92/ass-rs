//! Font files that come with a video or a script.

#[cfg(feature = "nostd")]
use alloc::{string::String, sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use fontdb::{Database as FontDatabase, FaceInfo, Language, Source, Stretch, Style, Weight, ID};
use ttf_parser::{fonts_in_collection, name::Name, name_id, Face, PlatformId};

use super::face_names::windows_names;

/// Bytes of a font collection before the places of its fonts, and of a place.
const COLLECTION_HEADER: usize = 12;
const COLLECTION_ENTRY: usize = 4;

/// Add the fonts in `file` to `database`, or none if it is not a font file.
///
/// fontdb only takes fonts that have a `PostScript` name and a family name in
/// Unicode or Mac Roman. As with libass, any family name will do.
pub(crate) fn add_font_file(database: &mut FontDatabase, file: Vec<u8>) {
    let file = Arc::new(file);
    let count = fonts_in_collection(&file).map_or(1, |count| count as usize);
    if count > 1 && COLLECTION_HEADER + count.saturating_mul(COLLECTION_ENTRY) > file.len() {
        return;
    }
    let source = Source::Binary(file.clone());
    let added = database.load_font_source(source.clone());
    let added: Vec<u32> = added
        .iter()
        .filter_map(|id| database.face(*id))
        .map(|face| face.index)
        .collect();
    (0..count as u32)
        .filter(|index| !added.contains(index))
        .filter_map(|index| face_info(&source, &Face::parse(&file, index).ok()?, index))
        .for_each(|face| {
            database.push_face_info(face);
        });
}

/// What is known about `face`, unless it has no family name.
fn face_info(source: &Source, face: &Face<'_>, index: u32) -> Option<FaceInfo> {
    let families = [
        windows_names(face, name_id::FAMILY),
        plain_names(face, name_id::TYPOGRAPHIC_FAMILY),
        plain_names(face, name_id::FAMILY),
    ];
    let families = families.into_iter().find(|names| !names.is_empty())?;
    let language = Language::English_UnitedStates;
    let style = match (face.is_italic(), face.is_oblique()) {
        (true, _) => Style::Italic,
        (_, true) => Style::Oblique,
        _ => Style::Normal,
    };
    let named = |name: &Name<'_>| name.name_id == name_id::POST_SCRIPT_NAME;
    let post_script_name = face.names().into_iter().filter(named).find_map(plain_name);
    Some(FaceInfo {
        id: ID::dummy(),
        source: source.clone(),
        index,
        families: families.into_iter().map(|name| (name, language)).collect(),
        post_script_name: post_script_name.unwrap_or_default(),
        style,
        weight: Weight(face.weight().to_number()),
        stretch: stretch(face.width().to_number()),
        monospaced: face.is_monospaced(),
    })
}

/// How wide a font with this width class is, from 1 to 9.
const fn stretch(class: u16) -> Stretch {
    match class {
        1 => Stretch::UltraCondensed,
        2 => Stretch::ExtraCondensed,
        3 => Stretch::Condensed,
        4 => Stretch::SemiCondensed,
        6 => Stretch::SemiExpanded,
        7 => Stretch::Expanded,
        8 => Stretch::ExtraExpanded,
        9 => Stretch::UltraExpanded,
        _ => Stretch::Normal,
    }
}

/// The names `id` of `face` that are Unicode or ASCII.
fn plain_names(face: &Face<'_>, id: u16) -> Vec<String> {
    let names = face.names().into_iter().filter(|name| name.name_id == id);
    names.filter_map(plain_name).collect()
}

fn plain_name(name: Name<'_>) -> Option<String> {
    let ascii = || {
        let is_ascii = name.platform_id == PlatformId::Macintosh && name.name.is_ascii();
        is_ascii.then(|| String::from_utf8_lossy(name.name).into_owned())
    };
    name.to_string().or_else(ascii)
}

#[cfg(test)]
mod tests {
    use super::super::find_font;
    use super::super::test_font::{build, Name};
    use super::{add_font_file, FontDatabase};
    use crate::pipeline::font_set::FontSet;

    fn utf16(name: &str) -> Vec<u8> {
        name.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    /// Which of the font files with the given names is found for a name. The
    /// first one is also found for names that no font has.
    fn found(files: &[&[Name<'_>]], name: &str) -> Option<usize> {
        let mut database = FontDatabase::new();
        for names in files {
            add_font_file(&mut database, build(2, &[], names));
        }
        assert_eq!(database.len(), files.len());
        let fonts = FontSet::new(database);
        let ids: Vec<_> = fonts.database().faces().map(|face| face.id).collect();
        let id = find_font(&fonts, name, 400, false).ok()?;
        ids.iter().position(|face| *face == id)
    }

    #[test]
    fn a_font_needs_no_postscript_name() {
        let files: [&[Name<'_>]; 3] = [
            &[(3, 1, 1, &utf16("First")), (3, 1, 6, &utf16("First"))],
            &[(3, 1, 1, &utf16("Second")), (3, 1, 4, &utf16("Its Face"))],
            &[(1, 0, 1, b"Third")],
        ];
        assert_eq!(found(&files, "Second"), Some(1));
        assert_eq!(found(&files, "Its Face"), Some(1));
        assert_eq!(found(&files, "Third"), Some(2));
        assert_eq!(found(&files, "Other"), Some(0));
    }

    #[cfg(feature = "legacy-encodings")]
    #[test]
    fn a_name_in_a_legacy_encoding_is_enough() {
        let files: [&[Name<'_>]; 2] = [
            &[(1, 0, 1, b"First"), (1, 0, 6, b"First")],
            &[(3, 2, 1, &[0x97, 0xED, 0x97, 0xAC])],
        ];
        assert_eq!(found(&files, "麗流"), Some(1));
    }

    #[test]
    fn what_has_no_family_name_is_left_out() {
        let mut database = FontDatabase::new();
        let files = [
            Vec::new(),
            b"not a font".to_vec(),
            build(2, &[], &[(3, 1, 4, &utf16("Only A Face"))]),
        ];
        for file in files {
            add_font_file(&mut database, file);
        }
        assert!(database.is_empty());
    }

    #[test]
    fn a_collection_with_an_impossible_count_is_left_out() {
        let mut database = FontDatabase::new();
        let file = [&b"ttcf"[..], &[0, 1, 0, 0], &[0xFF; 4], &[0; 64]].concat();
        add_font_file(&mut database, file);
        assert!(database.is_empty());
    }
}
