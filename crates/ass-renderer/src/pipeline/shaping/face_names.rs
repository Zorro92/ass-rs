//! The names and styles fonts are found by. fontdb reads only one kind of family
//! name and none stored in a legacy encoding.

#[cfg(feature = "nostd")]
use alloc::{string::String, sync::Arc, vec::Vec};
use std::path::Path;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use ahash::AHashMap;
use fontdb::{Database as FontDatabase, FaceInfo, Source, ID};
use read_fonts::types::NameId;
use read_fonts::TableProvider;

use super::font_names::windows_names;
use super::instances::{full_name, is_instance};
use super::open_font::open_font;
use super::synthetic_style::FaceStyle;

/// How a name stands for a face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NameMatch {
    /// It is the name of the face's family.
    Family,
    /// It is the name of this one face.
    Face,
}

/// The names of the faces of a font database.
pub(crate) struct NameIndex(AHashMap<ID, Arc<FaceNames>>);

impl NameIndex {
    /// Read the names of every face.
    pub(crate) fn of(database: &FontDatabase) -> Self {
        Self(read_names(database, database.faces()).collect())
    }

    /// The names of the faces of `database`, whose last ones are the faces of
    /// `last` with the names `names`. Only the names of the others are read.
    pub(crate) fn ending_with(database: &FontDatabase, last: &FontDatabase, names: &Self) -> Self {
        let count = database.len().saturating_sub(last.len());
        let copies = database.faces().skip(count).zip(last.faces());
        let copied =
            copies.filter_map(|(copy, face)| Some((copy.id, names.0.get(&face.id)?.clone())));
        let others = read_names(database, database.faces().take(count));
        Self(copied.chain(others).collect())
    }

    /// The style of `face`.
    pub(super) fn style(&self, face: &FaceInfo) -> FaceStyle {
        let names = self.0.get(&face.id);
        names.map_or_else(|| FaceStyle::listed(face), |names| names.style)
    }

    /// Whether `face` has the name `name`, in any case.
    pub(super) fn find(&self, face: &FaceInfo, name: &str) -> Option<NameMatch> {
        self.0.get(&face.id)?.find(face, name)
    }
}

/// Read the names of `faces` of `database`, opening each font file once.
fn read_names<'a>(
    database: &'a FontDatabase,
    faces: impl Iterator<Item = &'a FaceInfo>,
) -> impl Iterator<Item = (ID, Arc<FaceNames>)> + 'a {
    let mut files: AHashMap<&Path, Vec<&FaceInfo>> = AHashMap::new();
    let mut groups: Vec<Vec<&FaceInfo>> = Vec::new();
    for face in faces {
        match &face.source {
            Source::File(path) | Source::SharedFile(path, _) => {
                files.entry(path).or_default().push(face);
            }
            Source::Binary(_) => groups.push(Vec::from([face])),
        }
    }
    groups.extend(files.into_values());
    groups.into_iter().flat_map(|group| -> Vec<_> {
        let names = |data: &[u8]| -> Vec<_> {
            let name = |face: &&FaceInfo| (face.id, Arc::new(FaceNames::of(data, face)));
            group.iter().map(name).collect()
        };
        database
            .with_face_data(group[0].id, |data, _| names(data))
            .unwrap_or_else(|| names(&[]))
    })
}

#[derive(Default)]
struct FaceNames {
    style: FaceStyle,
    families: Vec<String>,
    full_names: Vec<String>,
    /// Whether the outlines are `PostScript` ones to libass. It asks the system
    /// about installed fonts and `FreeType` about embedded ones, which does not
    /// count `CFF2` outlines.
    postscript: bool,
}

impl FaceNames {
    /// The names libass takes from a font: the Windows family and full names.
    /// The family fontdb reads, which has all weights and widths where a
    /// Windows family has four styles, counts for installed fonts too, as
    /// with fontconfig. An embedded font has it only if it has no other.
    fn of(data: &[u8], info: &FaceInfo) -> Self {
        let is_installed = !matches!(info.source, Source::Binary(_));
        let read = |index| {
            let font = open_font(data, index)?;
            let full_names = if is_instance(index) {
                let families = info.families.iter().map(|(name, _)| name);
                families
                    .filter_map(|family| full_name(&font, index, family))
                    .collect()
            } else {
                windows_names(&font, NameId::FULL_NAME)
            };
            Some(Self {
                style: FaceStyle::of(&font),
                families: windows_names(&font, NameId::FAMILY_NAME),
                full_names,
                postscript: font.cff().is_ok() || is_installed && font.cff2().is_ok(),
            })
        };
        let mut names = read(info.index).unwrap_or_default();
        if is_installed || is_instance(info.index) {
            names.style = FaceStyle::listed(info);
        }
        if names.families.is_empty() || is_installed {
            let families = info.families.iter().map(|(name, _)| name.clone());
            names.families.extend(families);
        }
        names
    }

    /// The `PostScript` name counts for `PostScript` outlines and the full
    /// names for others.
    fn find(&self, info: &FaceInfo, name: &str) -> Option<NameMatch> {
        let is_in = |names: &[String]| names.iter().any(|own| own.eq_ignore_ascii_case(name));
        if is_in(&self.families) {
            return Some(NameMatch::Family);
        }
        let is_face = if self.postscript {
            info.post_script_name.eq_ignore_ascii_case(name)
        } else {
            is_in(&self.full_names)
        };
        is_face.then_some(NameMatch::Face)
    }
}

#[cfg(test)]
mod tests {
    use super::super::find_font;
    use super::super::test_font::{build, build_with_cff2, Name};
    use super::{FaceInfo, FaceNames, FontDatabase, Source};
    use crate::pipeline::font_set::FontSet;
    use read_fonts::{FontRef, TableProvider};
    use std::path::PathBuf;

    fn utf16(name: &str) -> Vec<u8> {
        name.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    /// Fonts with the given names, and which of them is found for a name. The
    /// first font is also found for names that no font has.
    fn found(fonts: &[&[Name<'_>]], name: &str) -> Option<usize> {
        let mut database = FontDatabase::new();
        for names in fonts {
            database.load_font_data(build(2, &[], names));
        }
        let fonts = FontSet::new(database);
        let ids: Vec<_> = fonts.database().faces().map(|face| face.id).collect();
        let id = find_font(&fonts, name, 400, false).ok()?;
        ids.iter().position(|face| *face == id)
    }

    #[test]
    fn fonts_named_only_in_legacy_records_are_found() {
        let garbled = [0x97, 0xED, 0x97, 0xAC];
        let fonts: [&[Name<'_>]; 3] = [
            &[(1, 0, 1, b"Other"), (1, 0, 6, b"Other")],
            &[
                (1, 0, 1, &garbled),
                (1, 0, 6, &garbled),
                (3, 2, 1, &utf16("麗流")),
            ],
            &[
                (1, 0, 1, b"Zed"),
                (1, 0, 6, b"Zed"),
                (3, 2, 4, &utf16("麗")),
            ],
        ];
        assert_eq!(found(&fonts, "麗流"), Some(1));
        assert_eq!(found(&fonts, "麗"), Some(2));
        assert_eq!(found(&fonts, "zed"), Some(2));
    }

    /// The Windows family has four styles at most and the typographic one all.
    #[test]
    fn embedded_fonts_are_found_by_their_windows_names() {
        let fonts: [&[Name<'_>]; 2] = [
            &[(3, 1, 1, &utf16("First")), (3, 1, 6, &utf16("First"))],
            &[
                (3, 1, 1, &utf16("Open Light")),
                (3, 1, 4, &utf16("Open Light Italic")),
                (3, 1, 6, &utf16("Open-LightItalic")),
                (3, 1, 16, &utf16("Open")),
            ],
        ];
        assert_eq!(found(&fonts, "Open Light"), Some(1));
        assert_eq!(found(&fonts, "open light italic"), Some(1));
        assert_eq!(found(&fonts, "Open"), Some(0));
        assert_eq!(found(&fonts, "Open-LightItalic"), Some(0));
    }

    /// The name that counts for a font with `CFF2` outlines depends on who tells
    /// libass about it: `FreeType` for embedded fonts and the system for others.
    #[test]
    fn embedded_cff2_fonts_are_found_by_their_full_names() {
        let names: [Name<'_>; 3] = [
            (3, 1, 1, &utf16("Open")),
            (3, 1, 4, &utf16("Open Regular")),
            (3, 1, 6, &utf16("Open-Regular")),
        ];
        let font = build_with_cff2(&names);
        assert!(FontRef::new(&font).expect("font").cff2().is_ok());
        let has_name = |names: &FaceNames, info: &FaceInfo, name| names.find(info, name).is_some();
        let mut database = FontDatabase::new();
        database.load_font_data(font.clone());
        let mut info = database.faces().next().expect("face").clone();
        let names = FaceNames::of(&font, &info);
        assert!(has_name(&names, &info, "Open Regular"));
        assert!(!has_name(&names, &info, "Open-Regular"));
        info.source = Source::File(PathBuf::new());
        let names = FaceNames::of(&font, &info);
        assert!(!has_name(&names, &info, "Open Regular"));
        assert!(has_name(&names, &info, "Open-Regular"));
    }

    /// Fonts of which the last one is a file with the family `Open Light` and
    /// the typographic family `Open`.
    fn with_file(test: &str) -> (FontSet, PathBuf) {
        let names: [Name<'_>; 3] = [
            (3, 1, 1, &utf16("Open Light")),
            (3, 1, 6, &utf16("Open-Light")),
            (3, 1, 16, &utf16("Open")),
        ];
        let name = format!("ass-{test}-{}.ttf", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, build(2, &[], &names)).expect("write");
        let mut database = FontDatabase::new();
        database.load_font_data(first_font());
        database.load_font_file(&path).expect("load");
        (FontSet::new(database), path)
    }

    fn first_font() -> Vec<u8> {
        build(2, &[], &[(1, 0, 1, b"First"), (1, 0, 6, b"First")])
    }

    /// A script with fonts must not make the names of every installed font be
    /// read again. Here they would be others the second time.
    #[test]
    fn known_names_are_not_read_again_for_a_set_with_more_fonts() {
        let (fonts, path) = with_file("known");
        assert!(find_font(&fonts, "Open Light", 400, false).is_ok());
        std::fs::write(&path, first_font()).expect("write");
        let more = fonts.with_files_first([first_font(), first_font()]);
        let last = more.database().faces().last().map(|face| face.id);
        assert_eq!(find_font(&more, "Open Light", 400, false).ok(), last);
        std::fs::remove_file(&path).expect("remove");
    }

    #[test]
    fn installed_fonts_are_found_by_their_typographic_family_too() {
        let (fonts, path) = with_file("typographic");
        let last = fonts.database().faces().last().map(|face| face.id);
        for name in ["Open", "Open Light"] {
            assert_eq!(find_font(&fonts, name, 400, false).ok(), last, "{name}");
        }
        std::fs::remove_file(&path).expect("remove");
    }
}
