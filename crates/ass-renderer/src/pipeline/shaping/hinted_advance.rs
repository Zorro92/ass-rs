//! The advance widths libass lays text out with. Whatever size the text is
//! drawn at, libass has FreeType hint its glyphs at a size of 256, where
//! their advances are whole pixels, and scales those. Lines come out up to
//! half a percent wider or narrower than the font's own widths make them,
//! while the outlines keep their size. The rounding was learned by comparing
//! the advances FreeType gives for the glyphs of a few hundred fonts.

use ttf_parser::{Face, Tag};

use super::glyph_size::SHAPING_SIZE;
use super::FontMetrics;

/// The longest `prep` table that does no hinting: it only sets how the
/// glyphs are smoothed.
const EMPTY_PROGRAM: usize = 7;

/// How the font units of a face become 1/64 pixels at the shaping size, as
/// factors in 1/65536.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct HintedAdvances {
    /// For advances.
    advance: i64,
    /// For what kerning and other positioning adds to them.
    exact: i64,
}

impl HintedAdvances {
    /// The factors for `face`, whose metrics are `metrics`.
    pub(super) fn of(face: &Face<'_>, metrics: &FontMetrics) -> Self {
        let units_per_em = i64::from(face.units_per_em());
        Self::new(units_per_em, unrounded_factor(metrics), has_whole_em(face))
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
        Self { advance, exact }
    }

    /// The advance, in 64ths of a pixel at the shaping size, of a glyph that is
    /// `own` units wide and has been given an advance of `shaped` units.
    pub(super) fn hinted(self, own: i32, shaped: i32) -> i64 {
        if shaped == 0 {
            return 0;
        }
        self.whole(own) + self.exact(shaped.saturating_sub(own))
    }

    /// The 64ths of a pixel at the shaping size that a glyph `own` units wide
    /// advances by.
    fn whole(self, own: i32) -> i64 {
        (scale(own, self.advance) + 32) & !63
    }

    /// `units` in 64ths of a pixel at the shaping size.
    pub(super) fn exact(self, units: i32) -> i64 {
        scale(units, self.exact)
    }

    /// The 64ths of a pixel at the shaping size in a font unit.
    pub(super) fn steps(self) -> f64 {
        self.exact as f64 / 65536.0
    }
}

/// How the font units of a face with these `metrics` become 1/64 pixels at
/// the shaping size, as a factor in 1/65536: its ascent and descent together
/// are as high as the size.
fn unrounded_factor(metrics: &FontMetrics) -> i64 {
    let height = match metrics.real_height() as i64 {
        height if height > 0 => height,
        _ => metrics.units_per_em as i64,
    };
    divide((SHAPING_SIZE * 64) << 16, height)
}

/// Whether the hinted advances of `face` are for an em of whole pixels: a
/// TrueType font can ask for that in its header, and the programs that hint
/// it, if it has any, see to it.
fn has_whole_em(face: &Face<'_>) -> bool {
    let table = |tag| face.raw_face().table(Tag::from_bytes(tag));
    let asks = table(b"head").is_some_and(|head| head.get(17).is_some_and(|flags| flags & 8 != 0));
    let hints = table(b"fpgm").is_some()
        || table(b"prep").is_some_and(|program| program.len() > EMPTY_PROGRAM);
    asks && hints && table(b"glyf").is_some()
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
        assert_eq!(advances.hinted(1479, 1479), 165 * 64);
        assert_eq!(advances.hinted(1139, 1139), 127 * 64);
        assert_eq!(factors(1000, 1250, false).hinted(600, 600), 123 * 64);
    }

    #[test]
    fn a_whole_em_changes_the_rounding() {
        assert_eq!(factors(2048, 2288, false).hinted(684, 684), 77 * 64);
        assert_eq!(factors(2048, 2288, true).hinted(684, 684), 76 * 64);
    }

    #[test]
    fn positioning_is_not_rounded_to_pixels() {
        let advances = factors(1000, 1000, false);
        assert_eq!(advances.hinted(500, 500), 128 * 64);
        assert_eq!(advances.hinted(500, 490), 128 * 64 - 164);
        assert_eq!(advances.hinted(500, 0), 0);
    }

    #[test]
    fn lines_are_whole_64ths_high() {
        let factors = factors(2048, 2288, false);
        let size = GlyphSize::from(16.0);
        assert_eq!(size.y(factors.exact(1854)), 830.0 / 64.0);
        assert_eq!(size.y(factors.exact(-434)), -194.0 / 64.0);
        assert_eq!(GlyphSize::from(0.0).y(factors.exact(1854)), 0.0);
    }

    #[test]
    fn huge_fonts_do_no_harm() {
        let huge = GlyphSize::from(f32::MAX);
        let advances = factors(16, 65535, true);
        assert_eq!(huge.x(advances.hinted(1, i32::MIN)).signum(), -1.0);
        let advances = factors(65535, 1, true);
        assert!(huge.x(advances.hinted(65535, i32::MAX)).is_infinite());
    }
}
