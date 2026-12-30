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

use ttf_parser::{Face, Tag};

use super::glyph_size::SHAPING_SIZE;
use super::{FontMetrics, GlyphSize};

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
    /// How many units the em has, and how many whole 64ths of a pixel. These
    /// are what HarfBuzz scales by whatever positions glyphs.
    em: (i64, i64),
}

impl HintedAdvances {
    /// The factors for `face`, whose metrics are `metrics`, when its glyphs are
    /// drawn at `size`.
    pub(super) fn of(face: &Face<'_>, metrics: &FontMetrics, size: GlyphSize) -> Self {
        let units_per_em = i64::from(face.units_per_em());
        if size.is_of_font() {
            return Self::in_font_units(units_per_em);
        }
        let has_whole_em = asks_for_whole_em(face) && is_hinted_by_code(face) == Some(true);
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
            em: (units_per_em, (units_per_em * exact) >> 16),
        }
    }

    /// The factors at a font size of 0.
    const fn in_font_units(units_per_em: i64) -> Self {
        Self {
            advance: None,
            exact: ONE,
            height: 0,
            em: (units_per_em, 0),
        }
    }

    /// The advance, in 64ths of a pixel at the shaping size, of a glyph that is
    /// `own` units wide and has been given an advance of `shaped` units. The
    /// auto-hinter may have made something else of its own width.
    pub(super) fn hinted(self, auto_hinted: Option<i64>, own: i32, shaped: i32) -> i64 {
        if shaped == 0 {
            return 0;
        }
        let whole = auto_hinted.unwrap_or_else(|| self.whole(own));
        whole + self.placed(shaped.saturating_sub(own))
    }

    /// The 64ths of a pixel at the shaping size that a glyph `own` units wide
    /// advances by.
    fn whole(self, own: i32) -> i64 {
        self.advance
            .map_or_else(|| i64::from(own), |factor| (scale(own, factor) + 32) & !63)
    }

    /// The `units` that the font adds to an advance or moves a glyph by, in
    /// 64ths of a pixel at the shaping size.
    pub(super) fn placed(self, units: i32) -> i64 {
        let (units_per_em, em) = self.em;
        (i64::from(units) * ((em << 16) / units_per_em) + 0x8000) >> 16
    }

    /// The `units` between the origins of a letter and a mark attached to it, in
    /// 64ths of a pixel at the shaping size.
    pub(super) fn attached(self, units: i32) -> i64 {
        let (units_per_em, em) = self.em;
        (units as f32 * (em as f32 / units_per_em as f32)).round() as i64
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

/// Whether the header of `face` asks for an em of whole pixels. The programs
/// that hint a font see to it, if it has any.
fn asks_for_whole_em(face: &Face<'_>) -> bool {
    let head = face.raw_face().table(Tag::from_bytes(b"head"));
    head.is_some_and(|head| head.get(17).is_some_and(|flags| flags & 8 != 0))
}

/// Whether `face` has programs that hint it, if it is a TrueType font. One
/// without them is hinted by the auto-hinter.
pub(super) fn is_hinted_by_code(face: &Face<'_>) -> Option<bool> {
    let table = |tag| face.raw_face().table(Tag::from_bytes(tag));
    let size = |tag| table(tag).map_or(0, <[u8]>::len);
    table(b"glyf")?;
    Some(size(b"fpgm") > 0 || size(b"prep") > EMPTY_PROGRAM)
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
        assert_eq!(advances.hinted(None, 1479, 1479), 165 * 64);
        assert_eq!(advances.hinted(None, 1139, 1139), 127 * 64);
        assert_eq!(factors(1000, 1250, false).hinted(None, 600, 600), 123 * 64);
    }

    #[test]
    fn a_whole_em_changes_the_rounding() {
        assert_eq!(factors(2048, 2288, false).hinted(None, 684, 684), 77 * 64);
        assert_eq!(factors(2048, 2288, true).hinted(None, 684, 684), 76 * 64);
    }

    /// The em is 14 563.55 64ths of a pixel high here.
    #[test]
    fn positioning_goes_by_an_em_of_whole_64ths() {
        let factors = factors(1000, 1125, false);
        assert_eq!(factors.exact(63), 918);
        assert_eq!((factors.placed(63), factors.attached(63)), (917, 917));
        assert_eq!(factors.hinted(None, 500, 563), 114 * 64 + 917);
    }

    #[test]
    fn halves_go_up_for_letters_and_away_from_zero_for_marks() {
        let factors = HintedAdvances::new(2000, 0x8000, false);
        assert_eq!((factors.placed(-1), factors.placed(1)), (0, 1));
        assert_eq!((factors.attached(-1), factors.attached(1)), (-1, 1));
    }

    #[test]
    fn positioning_is_not_rounded_to_pixels() {
        let advances = factors(1000, 1000, false);
        assert_eq!(advances.hinted(None, 500, 500), 128 * 64);
        assert_eq!(advances.hinted(None, 500, 490), 128 * 64 - 164);
        assert_eq!(advances.hinted(None, 500, 0), 0);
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
    fn what_the_auto_hinter_made_of_an_advance_counts() {
        let advances = factors(1000, 1000, false);
        assert_eq!(advances.hinted(Some(129 * 64), 500, 500), 129 * 64);
        assert_eq!(advances.hinted(Some(129 * 64), 500, 490), 129 * 64 - 164);
        assert_eq!(advances.hinted(Some(129 * 64), 500, 0), 0);
    }

    #[test]
    fn only_glyphs_have_a_size_at_a_font_size_of_zero() {
        let factors = HintedAdvances::in_font_units(1000);
        assert_eq!((factors.exact(-7), factors.steps()), (-7, 1.0));
        assert_eq!((factors.height(800), factors.height_steps()), (0, 0.0));
        assert_eq!((factors.placed(90), factors.attached(90)), (0, 0));
        assert_eq!(factors.hinted(None, 501, 501), 501);
        assert_eq!(factors.hinted(None, 501, 450), 501, "no kerning");
        assert_eq!(factors.hinted(None, 501, 0), 0, "a mark");
    }

    #[test]
    fn huge_fonts_do_no_harm() {
        let huge = GlyphSize::from(f32::MAX);
        let advances = factors(16, 65535, true);
        assert_eq!(huge.x(advances.hinted(None, 1, i32::MIN)).signum(), -1.0);
        let advances = factors(65535, 1, true);
        assert!(huge.x(advances.hinted(None, 65535, i32::MAX)).is_infinite());
    }
}
