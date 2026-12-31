//! Bold and italic made from a font that does not have them.

use fontdb::FaceInfo;
use read_fonts::tables::head::MacStyle;
use read_fonts::tables::os2::SelectionFlags;
use read_fonts::TableProvider;

use super::glyph_outline::GlyphOutline;
use super::shaping_fonts::StyledFont;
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
    /// What `font` lacks of a `weight` and of `italic`.
    pub(super) fn missing<'a>(font: &impl TableProvider<'a>, weight: u16, italic: bool) -> Self {
        let has = FaceStyle::of(font);
        Self {
            bold: !has.bold && weight > has.weight.saturating_add(WEIGHT_TOLERANCE),
            italic: italic && !has.italic,
        }
    }

    /// Put the `outline` of a glyph of `font` into this style. It is emboldened
    /// as if a font unit were `steps` of its units.
    pub(super) fn apply(self, outline: &mut GlyphOutline, font: &StyledFont, steps: f64) {
        if self.italic {
            outline.slant(if font.rules.tables().cff().is_ok() {
                POSTSCRIPT_SLANT
            } else {
                TRUETYPE_SLANT
            });
        }
        if self.bold {
            let em = f64::from(font.rules.units_per_em()) * steps;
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
    /// The style of `font` as libass reads it: some fonts have the weight in
    /// hundreds.
    pub(super) fn of<'a>(font: &impl TableProvider<'a>) -> Self {
        let (bold, italic) = style_flags(font);
        let weight = match font.os2().map_or(0, |os2| os2.us_weight_class()) {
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

/// Whether `font` is marked as bold and italic, in its `OS/2` table if it has
/// one, else in its header.
fn style_flags<'a>(font: &impl TableProvider<'a>) -> (bool, bool) {
    if let Ok(os2) = font.os2() {
        let has = |flag| os2.fs_selection().contains(flag);
        return (has(SelectionFlags::BOLD), has(SelectionFlags::ITALIC));
    }
    let style = font.head().map(|head| head.mac_style()).unwrap_or_default();
    let has = |flag| style.contains(flag);
    (has(MacStyle::BOLD), has(MacStyle::ITALIC))
}

#[cfg(test)]
mod tests {
    use super::super::glyph_outline::{GlyphOutline, Kind, OutlinePoint};
    use super::super::test_font::{build, build_with_cff2};
    use super::{FaceStyle, StyledFont, SyntheticStyle};
    use read_fonts::TableProvider;

    #[test]
    fn cff2_outlines_are_slanted_like_truetype_ones() {
        let slant = |font: &[u8]| {
            let font = StyledFont::read(font.to_vec(), 0).expect("font");
            let tables = font.rules.tables();
            let (x, y, kind) = (0, 1000, Kind::On);
            let mut outline = GlyphOutline {
                contours: vec![vec![OutlinePoint { x, y, kind }]],
            };
            SyntheticStyle::missing(&tables, 400, true).apply(&mut outline, &font, 1.0);
            (outline.contours[0][0].x, tables.cff2().is_ok())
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
