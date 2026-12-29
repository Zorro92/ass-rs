//! Bold and italic made from a font that does not have them.

use tiny_skia::{Path, Transform};
use ttf_parser::{Face, Tag};

use super::embolden::embolden;
use super::{BOLD, REGULAR};

/// How much lighter than wanted a font may be before it is emboldened.
const WEIGHT_TOLERANCE: u16 = 150;
/// How far a point moves to the right for its height in slanted TrueType
/// outlines, as GDI slants them, and in `PostScript` ones (10 degrees).
const TRUETYPE_SLANT: f32 = 0x5700 as f32 / 0x1_0000 as f32;
const POSTSCRIPT_SLANT: f32 = 0x2D24 as f32 / 0x1_0000 as f32;

/// What a font lacks of the style asked for. Its outlines are altered to make
/// up for that, as libass does; its advances stay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SyntheticStyle {
    /// The outlines are emboldened.
    pub bold: bool,
    /// The outlines are slanted.
    pub italic: bool,
}

impl SyntheticStyle {
    /// What `face` lacks of a `weight` and of `italic`.
    pub(super) fn missing(face: &Face<'_>, weight: u16, italic: bool) -> Self {
        let (is_bold, is_italic) = style_flags(face);
        Self {
            bold: !is_bold && weight > face_weight(face).saturating_add(WEIGHT_TOLERANCE),
            italic: italic && !is_italic,
        }
    }

    /// `outline` of a glyph of `face` in this style. The outline has its
    /// origin on the baseline, y pointing down, and `steps` units to a font
    /// unit.
    pub(super) fn apply(self, outline: Path, face: &Face<'_>, steps: f64) -> Option<Path> {
        let outline = if self.italic {
            let tables = face.tables();
            let slant = if tables.cff.is_some() || tables.cff2.is_some() {
                POSTSCRIPT_SLANT
            } else {
                TRUETYPE_SLANT
            };
            outline.transform(Transform::from_skew(-slant, 0.0))?
        } else {
            outline
        };
        if self.bold {
            let em = f64::from(face.units_per_em()) * steps;
            embolden(&outline, (em / 64.0).trunc() as f32)
        } else {
            Some(outline)
        }
    }
}

/// Whether `face` is bold and italic, from its `OS/2` table if it has one,
/// else from its header.
fn style_flags(face: &Face<'_>) -> (bool, bool) {
    if let Some(os2) = face.tables().os2 {
        return (os2.is_bold(), os2.style() == ttf_parser::Style::Italic);
    }
    let header = face.raw_face().table(Tag::from_bytes(b"head"));
    let mac_style = header.and_then(|header| header.get(45)).copied();
    let has = |flag| mac_style.is_some_and(|style| style & flag != 0);
    (has(1), has(2))
}

/// The weight of `face` as libass reads it: some fonts have it in hundreds.
fn face_weight(face: &Face<'_>) -> u16 {
    match face.tables().os2.map_or(0, |os2| os2.weight().to_number()) {
        0 if style_flags(face).0 => BOLD,
        0 | 5 => REGULAR,
        4 => 350,
        weight @ (1..=3 | 6..=9) => weight * 100,
        weight => weight,
    }
}
