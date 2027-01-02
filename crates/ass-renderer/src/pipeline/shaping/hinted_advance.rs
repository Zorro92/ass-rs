//! The advance widths libass lays text out with. Whatever size the text is
//! drawn at, libass has FreeType hint its glyphs at a size of 256, where
//! their advances are whole pixels, and scales those. Lines come out up to
//! half a percent wider or narrower than the font's own widths make them,
//! while the outlines keep their size. The rounding was learned by comparing
//! the advances FreeType gives for the glyphs of a few hundred fonts.
//!
//! At a font size of 0 FreeType leaves glyphs in font units, which libass takes
//! for 64ths of a pixel. Whatever else libass works out from the font is
//! nothing then: how high it is, where its lines go and what it moves glyphs by.

use read_fonts::tables::head::Flags;
use read_fonts::TableProvider;

use super::glyph_size::SHAPING_SIZE;
use super::shaping_fonts::StyledFont;
use super::FontMetrics;

/// The longest `prep` table that does no hinting: it only sets how the
/// glyphs are smoothed.
const EMPTY_PROGRAM: usize = 7;

/// A factor of one.
const ONE: i64 = 1 << 16;

/// How the font units of a face become 1/64 pixels at the shaping size, as
/// factors in 1/65536.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct HintedAdvances {
    /// For advances, unless they are left as they are.
    advance: Option<i64>,
    /// For outlines and what is not on the grid of whole pixels.
    exact: i64,
    /// For the heights and the thickness that the font says something has.
    height: i64,
    /// The height of the em in whole 64ths of a pixel. HarfBuzz scales by that
    /// whatever positions glyphs.
    em: i64,
}

impl HintedAdvances {
    /// The factors for `font`, whose metrics are `metrics`, unless its glyphs are
    /// drawn at the size of the font itself.
    pub(super) fn of(font: &StyledFont, metrics: &FontMetrics, is_of_font: bool) -> Self {
        if is_of_font {
            return Self::in_font_units();
        }
        let units_per_em = i64::from(font.rules.units_per_em());
        let has_whole_em = asks_for_whole_em(font) && is_hinted_by_code(font) == Some(true);
        Self::new(units_per_em, unrounded_factor(metrics), has_whole_em)
    }

    /// The factors for a face with this `exact` one. With `whole_em` its em is
    /// rounded to whole pixels first.
    fn new(units_per_em: i64, exact: i64, whole_em: bool) -> Self {
        let em = divide(units_per_em * exact, 64 << 16);
        let advance = if whole_em {
            divide((em * 64) << 16, units_per_em)
        } else {
            exact
        };
        Self {
            advance: Some(advance),
            exact,
            height: exact,
            em: (units_per_em * exact) >> 16,
        }
    }

    /// The factors at a font size of 0.
    const fn in_font_units() -> Self {
        Self {
            advance: None,
            exact: ONE,
            height: 0,
            em: 0,
        }
    }

    /// The advance, in 64ths of a pixel at the shaping size, of a glyph that is
    /// `own` units wide or high.
    pub(super) fn whole(self, own: i32) -> i64 {
        self.advance
            .map_or_else(|| i64::from(own), |factor| (scale(own, factor) + 32) & !63)
    }

    /// The same for a glyph that is `own` units high and that the auto-hinter
    /// scales by `hinted` 65536ths of a 64th of a pixel for a unit, if it does.
    pub(super) fn whole_height(self, own: i32, hinted: Option<i64>) -> i64 {
        let advance = self.advance.and(hinted).or(self.advance);
        Self { advance, ..self }.whole(own)
    }

    /// The pixels that a glyph from `low` to `high` lies in. All of these are
    /// 64ths of a pixel at the shaping size.
    pub(super) fn covered(self, (low, high): (i64, i64)) -> [i64; 2] {
        if self.advance.is_none() {
            return [low, high];
        }
        [low & !63, (high + 63) & !63]
    }

    /// The height of the em in 64ths of a pixel at the shaping size.
    pub(super) const fn em(self) -> i64 {
        self.em
    }

    /// How many 65536ths of a 64th of a pixel at the shaping size a font unit is.
    pub(super) const fn factor(self) -> i64 {
        self.exact
    }

    /// `units` in 64ths of a pixel at the shaping size.
    pub(super) fn exact(self, units: i32) -> i64 {
        scale(units, self.exact)
    }

    /// A height of `units` that the font gives, in 64ths of a pixel at the
    /// shaping size.
    pub(super) fn height(self, units: i32) -> i64 {
        scale(units, self.height)
    }

    /// The 64ths of a pixel at the shaping size in a font unit of an outline.
    pub(super) fn steps(self) -> f64 {
        self.exact as f64 / ONE as f64
    }

    /// The same for a font unit of a height.
    pub(super) fn height_steps(self) -> f64 {
        self.height as f64 / ONE as f64
    }
}

/// How the font units of a face with these `metrics` become 1/64 pixels at
/// the shaping size, as a factor in 1/65536: its ascent and descent together
/// are as high as the size.
fn unrounded_factor(metrics: &FontMetrics) -> i64 {
    divide((SHAPING_SIZE * 64) << 16, metrics.sized_height() as i64)
}

/// Whether the header of `font` asks for an em of whole pixels. The programs
/// that hint a font see to it, if it has any.
pub(super) fn asks_for_whole_em(font: &StyledFont) -> bool {
    let head = font.rules.tables().head();
    head.is_ok_and(|head| head.flags().contains(Flags::FORCE_INTEGER_PPEM))
}

/// Whether `font` has programs that hint it, if it is a TrueType font. One
/// without them is hinted by the auto-hinter.
pub(super) fn is_hinted_by_code(font: &StyledFont) -> Option<bool> {
    let tables = font.rules.tables();
    tables.glyf().ok()?;
    let [font_code, size_code] =
        [tables.fpgm(), tables.prep()].map(|code| code.map_or(0, <[u8]>::len));
    Some(font_code > 0 || size_code > EMPTY_PROGRAM)
}

/// `units` times `factor`, rounded to a whole number away from zero.
fn scale(units: i32, factor: i64) -> i64 {
    let units = i64::from(units);
    units.signum() * ((units.abs() * factor + 0x8000) >> 16)
}

/// `a / b` for positive numbers, rounded.
fn divide(a: i64, b: i64) -> i64 {
    (a + b / 2) / b
}

#[cfg(test)]
mod tests {
    use super::{divide, HintedAdvances};
    use crate::pipeline::shaping::GlyphSize;

    /// The factors for a face whose ascent and descent are `height` units
    /// together.
    fn factors(units_per_em: i64, height: i64, whole_em: bool) -> HintedAdvances {
        HintedAdvances::new(units_per_em, divide(16_384 << 16, height), whole_em)
    }

    #[test]
    fn advances_are_whole_pixels_at_the_shaping_size() {
        let advances = factors(2048, 2288, false);
        assert_eq!(advances.whole(1479), 165 * 64);
        assert_eq!(advances.whole(1139), 127 * 64);
        assert_eq!(factors(1000, 1250, false).whole(600), 123 * 64);
    }

    #[test]
    fn heights_are_scaled_before_they_are_rounded() {
        let advances = factors(1000, 1000, false);
        let larger = advances.exact * 1003 / 1000;
        assert_eq!(advances.whole_height(1000, None), 256 * 64);
        assert_eq!(advances.whole_height(1000, Some(larger)), 257 * 64);
        let in_units = HintedAdvances::in_font_units();
        assert_eq!(in_units.whole_height(1000, Some(larger)), 1000);
    }

    #[test]
    fn a_whole_em_changes_the_rounding() {
        assert_eq!(factors(2048, 2288, false).whole(684), 77 * 64);
        assert_eq!(factors(2048, 2288, true).whole(684), 76 * 64);
    }

    /// The em is 14 563.55 64ths of a pixel high here.
    #[test]
    fn positioning_goes_by_an_em_of_whole_64ths() {
        assert_eq!(factors(1000, 1125, false).em(), 14_563);
    }

    #[test]
    fn glyphs_cover_whole_pixels() {
        let factors = factors(1000, 1000, false);
        assert_eq!(factors.covered((-1, 1)), [-64, 64]);
        assert_eq!(factors.covered((0, 8192)), [0, 128 * 64]);
        assert_eq!(HintedAdvances::in_font_units().covered((-1, 1)), [-1, 1]);
    }

    #[test]
    fn lines_are_whole_64ths_high() {
        let factors = factors(2048, 2288, false);
        let size = GlyphSize::from(16.0);
        assert_eq!(size.y(factors.height(1854)), 830.0 / 64.0);
        assert_eq!(size.y(factors.height(-434)), -194.0 / 64.0);
        assert_eq!(GlyphSize::from(0.0).y(factors.height(1854)), 0.0);
    }

    #[test]
    fn only_glyphs_have_a_size_at_a_font_size_of_zero() {
        let factors = HintedAdvances::in_font_units();
        assert_eq!((factors.exact(-7), factors.steps()), (-7, 1.0));
        assert_eq!((factors.height(800), factors.height_steps()), (0, 0.0));
        assert_eq!((factors.em(), factors.whole(501)), (0, 501));
        assert_eq!(factors.covered((-7, 9)), [-7, 9]);
    }

    #[test]
    fn huge_fonts_do_no_harm() {
        let huge = GlyphSize::from(f32::MAX);
        assert_eq!(factors(16, 65535, true).whole(1), 0);
        let advances = factors(65535, 1, true);
        assert!(huge.x(advances.whole(65535)).is_infinite());
    }
}
