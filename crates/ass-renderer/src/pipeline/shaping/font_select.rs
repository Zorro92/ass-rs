//! Font selection modelled on libass's font selector.
//!
//! A family is matched by name and its closest style is picked; a font that
//! lacks a character is replaced by the default family, then by the first
//! system fallback font that has it. Metric-compatible aliases stand in for
//! the substitutions fontconfig supplies to libass.

#[cfg(feature = "nostd")]
use alloc::{format, vec::Vec};

use crate::utils::RenderError;
use fontdb::{Database as FontDatabase, FaceInfo, ID as FontId};

use super::aliases::with_aliases;

/// Family used when the requested one has no face or lacks a character, as
/// players configure libass.
const DEFAULT_FAMILY: &str = "Arial";

/// Find the font for `family`: the family itself (a leading `@` for vertical
/// text is ignored), then the default family, then the first system fallback
/// font.
pub fn find_font(
    font_database: &FontDatabase,
    family: &str,
    bold: bool,
    italic: bool,
) -> Result<FontId, RenderError> {
    find_face(font_database, family, bold, italic, None)
        .or_else(|| font_database.faces().next().map(|face| face.id))
        .ok_or_else(|| {
            RenderError::FontError(format!(
                "Font '{family}' not found and no fallback available"
            ))
        })
}

/// Find a font with a glyph for `ch`, in the order [`find_font`] tries
/// families. Returns `None` when no installed font has the character.
pub fn find_font_for_char(
    font_database: &FontDatabase,
    family: &str,
    bold: bool,
    italic: bool,
    ch: char,
) -> Option<FontId> {
    find_face(font_database, family, bold, italic, Some(ch))
}

fn find_face(
    db: &FontDatabase,
    family: &str,
    bold: bool,
    italic: bool,
    ch: Option<char>,
) -> Option<FontId> {
    let family = family.strip_prefix('@').unwrap_or(family);
    let in_family = |name: &str| select(db, &with_aliases(name), bold, italic, ch);
    Some(family)
        .filter(|name| !name.is_empty())
        .and_then(in_family)
        .or_else(|| in_family(DEFAULT_FAMILY))
        .or_else(|| {
            let name = super::fallback::system_family(db, ch)?;
            select(db, &[name.as_str()], bold, italic, ch)
        })
}

/// The best face for the first of `names` that has one, as libass's
/// `find_font`: a family member scored by style, or an exact PostScript name.
/// Families named only in legacy-encoded name records match too.
fn select(
    db: &FontDatabase,
    names: &[&str],
    bold: bool,
    italic: bool,
    ch: Option<char>,
) -> Option<FontId> {
    names.iter().find_map(|name| {
        let mut best: Option<(u32, FontId)> = None;
        for face in db.faces() {
            let score = if face
                .families
                .iter()
                .any(|(f, _)| f.eq_ignore_ascii_case(name))
                || super::legacy_names::has_legacy_name(db, face, name)
            {
                style_distance(face, bold, italic)
            } else if face.post_script_name.eq_ignore_ascii_case(name) {
                0
            } else {
                continue;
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

/// libass's style similarity score: lower is closer.
pub(super) fn style_distance(face: &FaceInfo, bold: bool, italic: bool) -> u32 {
    let face_italic = face.style != fontdb::Style::Normal;
    let slant = match (italic, face_italic) {
        (true, false) => 1,
        (false, true) => 4,
        _ => 0,
    };
    let wanted = if bold { 700 } else { 400 };
    let mut weight = i32::from(face.weight.0);
    if wanted > weight + 150 {
        weight += 120;
    }
    slant + 73 * (weight - wanted).unsigned_abs() / 256
}

/// Whether the face has outlines and, when `ch` is given, a glyph for it.
/// Bitmap-only fonts (colour emoji) are skipped, as libass only lists
/// outline fonts.
pub(super) fn has_glyph(db: &FontDatabase, id: FontId, ch: Option<char>) -> bool {
    db.with_face_data(id, |data, index| {
        ttf_parser::Face::parse(data, index).is_ok_and(|face| {
            let tables = face.tables();
            let outlines = tables.glyf.is_some() || tables.cff.is_some() || tables.cff2.is_some();
            outlines && ch.is_none_or(|ch| super::charmap::glyph_index(&face, ch).is_some())
        })
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::style_distance;

    fn face(weight: u16, style: fontdb::Style) -> fontdb::FaceInfo {
        fontdb::FaceInfo {
            id: fontdb::ID::dummy(),
            source: fontdb::Source::Binary(std::sync::Arc::new(Vec::<u8>::new())),
            index: 0,
            families: Vec::new(),
            post_script_name: "Test".to_string(),
            style,
            weight: fontdb::Weight(weight),
            stretch: fontdb::Stretch::Normal,
            monospaced: false,
        }
    }

    #[test]
    fn style_distance_matches_libass() {
        let regular = face(400, fontdb::Style::Normal);
        let bold = face(700, fontdb::Style::Normal);
        let italic = face(400, fontdb::Style::Italic);
        assert_eq!(style_distance(&regular, false, false), 0);
        assert_eq!(style_distance(&bold, true, false), 0);
        assert_eq!(style_distance(&bold, false, false), 85);
        assert_eq!(style_distance(&regular, true, false), 51);
        assert_eq!(style_distance(&italic, false, false), 4);
        assert_eq!(style_distance(&regular, false, true), 1);
        assert_eq!(
            style_distance(&face(550, fontdb::Style::Normal), true, false),
            42
        );
        assert_eq!(
            style_distance(&face(549, fontdb::Style::Normal), true, false),
            8
        );
    }
}
