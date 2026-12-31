//! Font files that come with a video or a script.

#[cfg(feature = "nostd")]
use alloc::{string::String, sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use fontdb::{Database as FontDatabase, FaceInfo, Language, Source, Stretch, Style, Weight, ID};
use read_fonts::tables::os2::SelectionFlags;
use read_fonts::types::{Fixed, NameId};
use read_fonts::{FontRef, TableProvider};

use super::font_names::{plain_names, windows_names};
use super::open_font::open_font;

/// Bytes of a font collection before the places of its fonts, and of a place.
const COLLECTION_HEADER: usize = 12;
const COLLECTION_ENTRY: usize = 4;

/// The first version of the table `OS/2` with a mark for oblique fonts.
const OBLIQUE_VERSION: u16 = 4;

/// Add the fonts in `file` to `database`, or none if it is not a font file.
///
/// fontdb only takes fonts that have a `PostScript` name and a family name in
/// Unicode or Mac Roman. As with libass, any family name will do.
pub(crate) fn add_font_file(database: &mut FontDatabase, file: Vec<u8>) {
    let file = Arc::new(file);
    let Some(count) = font_count(&file) else {
        return;
    };
    let source = Source::Binary(file.clone());
    let added = database.load_font_source(source.clone());
    let added: Vec<u32> = added
        .iter()
        .filter_map(|id| database.face(*id))
        .map(|face| face.index)
        .collect();
    (0..count)
        .filter(|index| !added.contains(index))
        .filter_map(|index| face_info(&source, &open_font(&file, index)?, index))
        .for_each(|face| {
            database.push_face_info(face);
        });
}

/// How many fonts `file` has if it is a font file, or `None` if it is a
/// collection that ends before the last of them.
fn font_count(file: &[u8]) -> Option<u32> {
    if !file.starts_with(b"ttcf") {
        return Some(1);
    }
    let count = u32::from_be_bytes(*file.get(8..)?.first_chunk()?);
    let end = (count as usize).checked_mul(COLLECTION_ENTRY)?;
    (end <= file.len() - COLLECTION_HEADER).then_some(count)
}

/// What is known about `font`, unless it has no family name.
fn face_info(source: &Source, font: &FontRef<'_>, index: u32) -> Option<FaceInfo> {
    let families = [
        windows_names(font, NameId::FAMILY_NAME),
        plain_names(font, NameId::TYPOGRAPHIC_FAMILY_NAME),
        plain_names(font, NameId::FAMILY_NAME),
    ];
    let families = families.into_iter().find(|names| !names.is_empty())?;
    let language = Language::English_UnitedStates;
    let (os2, post) = (font.os2().ok(), font.post().ok());
    let is_marked = |flag, version| {
        let os2 = os2.as_ref().filter(|os2| os2.version() >= version);
        os2.is_some_and(|os2| os2.fs_selection().contains(flag))
    };
    let leans = post
        .as_ref()
        .is_some_and(|post| post.italic_angle() != Fixed::ZERO);
    let style = if leans || is_marked(SelectionFlags::ITALIC, 0) {
        Style::Italic
    } else if is_marked(SelectionFlags::OBLIQUE, OBLIQUE_VERSION) {
        Style::Oblique
    } else {
        Style::Normal
    };
    let mut post_script_names = plain_names(font, NameId::POSTSCRIPT_NAME).into_iter();
    let weight = os2.as_ref().map(|os2| Weight(os2.us_weight_class()));
    Some(FaceInfo {
        id: ID::dummy(),
        source: source.clone(),
        index,
        families: families.into_iter().map(|name| (name, language)).collect(),
        post_script_name: post_script_names.next().unwrap_or_default(),
        style,
        weight: weight.unwrap_or_default(),
        stretch: stretch(os2.map_or(0, |os2| os2.us_width_class())),
        monospaced: post.is_some_and(|post| post.is_fixed_pitch() != 0),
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
