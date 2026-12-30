//! Bold and italic made from a font that does not have them.

use fontdb::FaceInfo;
use ttf_parser::{Face, Tag};

use super::glyph_outline::GlyphOutline;
use super::{BOLD, REGULAR};

/// How much lighter than wanted a font may be before it is emboldened.
const WEIGHT_TOLERANCE: u16 = 150;
/// How far a point moves to the right for its height in slanted TrueType
/// outlines, as GDI slants them, and in `PostScript` ones (10 degrees). Those
/// of a `CFF2` table are slanted like the former, for `FreeType` tells libass of
/// `PostScript` outlines in `CFF` tables only.
const TRUETYPE_SLANT: f64 = 0x5700 as f64 / 0x1_0000 as f64;
const POSTSCRIPT_SLANT: f64 = 0x2D24 as f64 / 0x1_0000 as f64;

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
        let has = FaceStyle::of(face);
        Self {
            bold: !has.bold && weight > has.weight.saturating_add(WEIGHT_TOLERANCE),
            italic: italic && !has.italic,
        }
    }

    /// Put the `outline` of a glyph of `face` into this style. It is emboldened
    /// as if a font unit were `steps` of its units.
    pub(super) fn apply(self, outline: &mut GlyphOutline, face: &Face<'_>, steps: f64) {
        if self.italic {
            outline.slant(if face.tables().cff.is_some() {
                POSTSCRIPT_SLANT
            } else {
                TRUETYPE_SLANT
            });
        }
        if self.bold {
            let em = f64::from(face.units_per_em()) * steps;
            outline.embolden((em.round() / 64.0) as i32);
        }
    }
}

/// The style a font says it has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct FaceStyle {
    /// The weight, where 400 is regular and 700 is bold.
    pub(super) weight: u16,
    /// Whether it is marked as bold, whatever its weight is.
    pub(super) bold: bool,
    /// Whether it is marked as italic.
    pub(super) italic: bool,
}

impl FaceStyle {
    /// The style of `face` as libass reads it: some fonts have the weight in
    /// hundreds.
    pub(super) fn of(face: &Face<'_>) -> Self {
        let (bold, italic) = style_flags(face);
        let weight = match face.tables().os2.map_or(0, |os2| os2.weight().to_number()) {
            0 if bold => BOLD,
            0 | 5 => REGULAR,
            4 => 350,
            weight @ (1..=3 | 6..=9) => weight * 100,
            weight => weight,
        };
        Self {
            weight,
            bold,
            italic,
        }
    }

    /// The style fontdb lists for a font, which libass gets from the system for
    /// installed fonts, without the mark for bold.
    pub(super) fn listed(info: &FaceInfo) -> Self {
        Self {
            weight: info.weight.0,
            bold: false,
            italic: info.style != fontdb::Style::Normal,
        }
    }

    /// libass's style similarity score for a wanted `weight` and `italic`: lower
    /// is closer.
    pub(super) fn distance(self, weight: u16, italic: bool) -> u32 {
        let slant = match (italic, self.italic) {
            (true, false) => 1,
            (false, true) => 4,
            _ => 0,
        };
        let wanted = i32::from(weight);
        let mut has = i32::from(self.weight);
        if !self.bold && wanted > has + i32::from(WEIGHT_TOLERANCE) {
            has += 120;
        }
        slant + 73 * (has - wanted).unsigned_abs() / 256
    }
}

/// Whether `face` is marked as bold and italic, in its `OS/2` table if it has
/// one, else in its header.
fn style_flags(face: &Face<'_>) -> (bool, bool) {
    if let Some(os2) = face.tables().os2 {
        return (os2.is_bold(), os2.style() == ttf_parser::Style::Italic);
    }
    let header = face.raw_face().table(Tag::from_bytes(b"head"));
    let mac_style = header.and_then(|header| header.get(45)).copied();
    let has = |flag| mac_style.is_some_and(|style| style & flag != 0);
    (has(1), has(2))
}

#[cfg(test)]
mod tests {
    use super::super::glyph_outline::{GlyphOutline, Kind, OutlinePoint};
    use super::super::test_font::{build, build_with_cff2};
    use super::{Face, FaceStyle, SyntheticStyle};

    #[test]
    fn cff2_outlines_are_slanted_like_truetype_ones() {
        let slant = |font: &[u8]| {
            let face = Face::parse(font, 0).expect("font");
            let (x, y, kind) = (0, 1000, Kind::On);
            let mut outline = GlyphOutline {
                contours: vec![vec![OutlinePoint { x, y, kind }]],
            };
            SyntheticStyle::missing(&face, 400, true).apply(&mut outline, &face, 1.0);
            (outline.contours[0][0].x, face.tables().cff2.is_some())
        };
        assert_eq!(slant(&build(1, &[], &[])), (340, false));
        assert_eq!(slant(&build_with_cff2(&[])), (340, true));
    }

    #[test]
    fn style_distance_matches_libass() {
        let style = |weight| FaceStyle {
            weight,
            ..FaceStyle::default()
        };
        let italic = FaceStyle {
            italic: true,
            ..style(400)
        };
        let marked_bold = FaceStyle {
            bold: true,
            ..style(400)
        };
        assert_eq!(style(400).distance(400, false), 0);
        assert_eq!(style(700).distance(700, false), 0);
        assert_eq!(style(700).distance(400, false), 85);
        assert_eq!(style(400).distance(700, false), 51);
        assert_eq!(marked_bold.distance(700, false), 85);
        assert_eq!(italic.distance(400, false), 4);
        assert_eq!(style(400).distance(400, true), 1);
        assert_eq!(style(400).distance(600, false), 22);
        assert_eq!(style(700).distance(600, false), 28);
        assert_eq!(style(550).distance(700, false), 42);
        assert_eq!(style(549).distance(700, false), 8);
    }
}
