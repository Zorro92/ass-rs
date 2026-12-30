//! Font selection modelled on libass's font selector.
//!
//! A family is matched by name and its closest style is picked; a font that
//! lacks a character is replaced by the default family, then by the first
//! system fallback font that has it. Metric-compatible aliases stand in for
//! the substitutions fontconfig supplies to libass.

#[cfg(feature = "nostd")]
use alloc::{format, string::String, vec::Vec};
use std::sync::{Mutex, PoisonError};

use crate::pipeline::font_set::FontSet;
use crate::utils::RenderError;
use ahash::AHashMap;
use fontdb::{Database as FontDatabase, ID as FontId};

use super::aliases::with_aliases;
use super::face_names::NameMatch;
use super::instances::parse_face;

/// Family used when the requested one has no face or lacks a character, as
/// players configure libass.
const DEFAULT_FAMILY: &str = "Arial";

/// The most lookups a font set remembers.
const MAX_FOUND: usize = 8192;

/// What a font is looked up by: its family, weight and slant, and a character
/// it must have.
type Wanted = (String, u16, bool, Option<char>);

/// The faces that were looked up in a font set. A lookup goes through all of
/// its fonts, and text whose size is animated repeats it in every frame.
#[derive(Default)]
pub(crate) struct FoundFaces(Mutex<AHashMap<Wanted, Option<FontId>>>);

impl FoundFaces {
    /// The face found for `wanted` before, or by `find` now.
    fn get_or_find(&self, wanted: Wanted, find: impl FnOnce() -> Option<FontId>) -> Option<FontId> {
        let found = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(face) = found().get(&wanted) {
            return *face;
        }
        let face = find();
        let mut found = found();
        if found.len() >= MAX_FOUND {
            found.clear();
        }
        found.insert(wanted, face);
        face
    }
}

/// Find the font for `family`: the family itself (a leading `@` for vertical
/// text is ignored), then the default family, then the first system fallback
/// font.
pub fn find_font(
    fonts: &FontSet,
    family: &str,
    weight: u16,
    italic: bool,
) -> Result<FontId, RenderError> {
    find_face(fonts, family, weight, italic, None)
        .or_else(|| fonts.database().faces().next().map(|face| face.id))
        .ok_or_else(|| {
            RenderError::FontError(format!(
                "Font '{family}' not found and no fallback available"
            ))
        })
}

/// Find a font with a glyph for `ch`, in the order [`find_font`] tries
/// families. Returns `None` when no installed font has the character.
pub fn find_font_for_char(
    fonts: &FontSet,
    family: &str,
    weight: u16,
    italic: bool,
    ch: char,
) -> Option<FontId> {
    find_face(fonts, family, weight, italic, Some(ch))
}

fn find_face(
    fonts: &FontSet,
    family: &str,
    weight: u16,
    italic: bool,
    ch: Option<char>,
) -> Option<FontId> {
    let wanted = (family.into(), weight, italic, ch);
    let search = || search_face(fonts, family, weight, italic, ch);
    fonts.found().get_or_find(wanted, search)
}

fn search_face(
    fonts: &FontSet,
    family: &str,
    weight: u16,
    italic: bool,
    ch: Option<char>,
) -> Option<FontId> {
    let family = family.strip_prefix('@').unwrap_or(family);
    let in_family = |name: &str| select(fonts, &with_aliases(name), weight, italic, ch);
    Some(family)
        .filter(|name| !name.is_empty())
        .and_then(in_family)
        .or_else(|| in_family(DEFAULT_FAMILY))
        .or_else(|| {
            let name = super::fallback::system_family(fonts.database(), ch)?;
            select(fonts, &[name.as_str()], weight, italic, ch)
        })
}

/// The best face for the first of `names` that has one, as libass's
/// `find_font`: a family member scored by style, or the face with that name.
fn select(
    fonts: &FontSet,
    names: &[&str],
    weight: u16,
    italic: bool,
    ch: Option<char>,
) -> Option<FontId> {
    let db = fonts.database();
    names.iter().find_map(|name| {
        let mut best: Option<(u32, FontId)> = None;
        for face in db.faces() {
            let score = match fonts.names().find(face, name) {
                Some(NameMatch::Family) => fonts.names().style(face).distance(weight, italic),
                Some(NameMatch::Face) => 0,
                None => continue,
            };
            if best.is_some_and(|(min, _)| score >= min) || !has_glyph(db, face.id, ch) {
                continue;
            }
            best = Some((score, face.id));
            if score == 0 {
                break;
            }
        }
        best.map(|(_, id)| id)
    })
}

/// Whether the face has outlines and, when `ch` is given, a glyph for it.
/// Bitmap-only fonts (colour emoji) are skipped, as libass only lists
/// outline fonts.
pub(super) fn has_glyph(db: &FontDatabase, id: FontId, ch: Option<char>) -> bool {
    db.with_face_data(id, |data, index| {
        parse_face(data, index).is_some_and(|face| {
            let tables = face.tables();
            let outlines = tables.glyf.is_some() || tables.cff.is_some() || tables.cff2.is_some();
            outlines && ch.is_none_or(|ch| super::charmap::glyph_index(&face, ch).is_some())
        })
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::super::test_font::{build_with_boxes, build_with_style};
    use super::{find_font, find_font_for_char, FontSet, FoundFaces};

    #[test]
    fn a_face_is_searched_once() {
        let found = FoundFaces::default();
        let wanted = |family: &str, ch| (family.to_string(), 400, false, ch);
        let id = Some(fontdb::ID::dummy());
        assert_eq!(found.get_or_find(wanted("A", None), || id), id);
        assert_eq!(found.get_or_find(wanted("A", None), || None), id);
        assert_eq!(found.get_or_find(wanted("A", Some('x')), || None), None);
        assert_eq!(found.get_or_find(wanted("A", Some('x')), || id), None);
        assert_eq!(found.get_or_find(wanted("B", None), || None), None);
    }

    #[test]
    fn a_font_added_later_is_found() {
        let mut fonts = FontSet::new(fontdb::Database::new());
        let find = |fonts: &FontSet| find_font_for_char(fonts, "Late", 400, false, 'A');
        assert_eq!(find(&fonts), None);
        let names = [(3, 1, 1, &b"\0L\0a\0t\0e"[..]), (1, 0, 6, b"Late")];
        let boxes = [[0; 4], [0, 0, 100, 100]];
        let font = build_with_boxes(2, &[(3, 1, &[(0x41, 1)])], &names, None, &boxes);
        fonts.database_mut().load_font_data(font);
        assert!(find(&fonts).is_some());
    }

    #[test]
    fn a_missing_family_is_replaced_by_its_copy() {
        let load = |fonts: &mut FontSet, family: &str| {
            let wide: Vec<u8> = family.bytes().flat_map(|byte| [0, byte]).collect();
            let names = [(3, 1, 1, &wide[..]), (1, 0, 6, family.as_bytes())];
            let boxes = [[0; 4], [0, 0, 100, 100]];
            let font = build_with_boxes(2, &[(3, 1, &[(0x41, 1)])], &names, None, &boxes);
            fonts.database_mut().load_font_data(font);
        };
        let mut fonts = FontSet::new(fontdb::Database::new());
        ["Arial", "Standard Symbols PS", "Tinos"]
            .iter()
            .for_each(|family| load(&mut fonts, family));
        let family = |name: &str| {
            let id = find_font_for_char(&fonts, name, 400, false, 'A')?;
            let face = fonts.database().face(id)?;
            Some(face.post_script_name.clone())
        };
        assert_eq!(family("Symbol").as_deref(), Some("Standard Symbols PS"));
        assert_eq!(family("serif").as_deref(), Some("Tinos"));
        assert_eq!(family("Unknown").as_deref(), Some("Arial"));
    }

    /// Which of the embedded fonts of a family is used for a weight. The fonts
    /// are given by the weight class and the style flags they have.
    fn chosen(styles: &[(u16, u16)], weight: u16, italic: bool) -> Option<usize> {
        let mut fonts = FontSet::new(fontdb::Database::new());
        let names = [(3, 1, 1, &b"\0F"[..]), (1, 0, 6, b"F")];
        for (class, flags) in styles {
            let font = build_with_style(&names, *class, *flags);
            fonts.database_mut().load_font_data(font);
        }
        let id = find_font(&fonts, "F", weight, italic).ok()?;
        let ids: Vec<_> = fonts.database().faces().map(|face| face.id).collect();
        ids.iter().position(|face| *face == id)
    }

    #[test]
    fn an_embedded_font_is_chosen_by_its_own_style() {
        const BOLD_FLAG: u16 = 1 << 5;
        const REGULAR_FLAG: u16 = 1 << 6;
        let in_hundreds = [(4, REGULAR_FLAG), (7, BOLD_FLAG)];
        assert_eq!(chosen(&in_hundreds, 400, false), Some(0));
        assert_eq!(chosen(&in_hundreds, 700, false), Some(1));
        let without_weights = [(0, BOLD_FLAG), (0, REGULAR_FLAG)];
        assert_eq!(chosen(&without_weights, 400, false), Some(1));
        assert_eq!(chosen(&without_weights, 700, false), Some(0));
        let flagged_bold = [(400, BOLD_FLAG), (300, REGULAR_FLAG)];
        assert_eq!(chosen(&flagged_bold, 700, false), Some(1));
        let slanted = [(400, REGULAR_FLAG), (400, 1)];
        assert_eq!(chosen(&slanted, 400, false), Some(0));
        assert_eq!(chosen(&slanted, 400, true), Some(1));
    }
}
