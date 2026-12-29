//! The advance widths libass lays text out with. Whatever size the text is
//! drawn at, libass has FreeType hint its glyphs at a size of 256, where
//! their advances are whole pixels, and scales those. Lines come out up to
//! half a percent wider or narrower than the font's own widths make them,
//! while the outlines keep their size. The rounding was learned by comparing
//! the advances FreeType gives for the glyphs of a few hundred fonts.

use ttf_parser::{Face, Tag};

use super::FontMetrics;
use crate::utils::to_64ths;

/// The size libass shapes text at.
const SHAPING_SIZE: i64 = 256;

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

    /// The advance in pixels at `font_size` of a glyph that is `own` units
    /// wide and has been given an advance of `shaped` units.
    pub(super) fn pixels(self, own: i32, shaped: i32, font_size: f32) -> f32 {
        if shaped == 0 {
            return 0.0;
        }
        let advance = self.whole(own) + self.exact(shaped.saturating_sub(own));
        at_size(advance, font_size)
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

    /// The pixels at `font_size` that a line gets above or below its baseline
    /// for a font whose ascent or descent is `units`.
    pub(super) fn line_part(self, units: f32, font_size: f32) -> f32 {
        at_size(self.exact(units as i32), font_size)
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

/// The pixels at `font_size` in a 64th of a pixel at the shaping size.
pub(super) fn unit_size(font_size: f32) -> f64 {
    f64::from(font_size) / (SHAPING_SIZE * 64) as f64
}

/// A `length` in 64ths at the shaping size as pixels at `font_size`.
fn at_size(length: i64, font_size: f32) -> f32 {
    to_64ths(length as f32 / 64.0 * font_size / SHAPING_SIZE as f32)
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

    /// The factors for a face whose ascent and descent are `height` units
    /// together.
    fn factors(units_per_em: i64, height: i64, whole_em: bool) -> HintedAdvances {
        HintedAdvances::new(units_per_em, divide(16_384 << 16, height), whole_em)
    }

    #[test]
    fn advances_are_whole_pixels_at_the_shaping_size() {
        let advances = factors(2048, 2288, false);
        assert_eq!(advances.pixels(1479, 1479, 256.0), 165.0);
        assert_eq!(advances.pixels(1139, 1139, 256.0), 127.0);
        let large = factors(1000, 1250, false);
        assert_eq!(large.pixels(600, 600, 256.0), 123.0);
    }

    #[test]
    fn other_sizes_scale_the_whole_pixels() {
        let advances = factors(2048, 2288, false);
        assert_eq!(advances.pixels(1479, 1479, 512.0), 330.0);
        assert_eq!(advances.pixels(1479, 1479, 60.0), 2475.0 / 64.0);
        assert_eq!(advances.pixels(1479, 1479, 0.0), 0.0);
    }

    #[test]
    fn a_whole_em_changes_the_rounding() {
        let exact = factors(2048, 2288, false);
        let whole = factors(2048, 2288, true);
        assert_eq!(exact.pixels(684, 684, 256.0), 77.0);
        assert_eq!(whole.pixels(684, 684, 256.0), 76.0);
    }

    #[test]
    fn positioning_is_not_rounded_to_pixels() {
        let advances = factors(1000, 1000, false);
        assert_eq!(advances.pixels(500, 500, 256.0), 128.0);
        assert_eq!(advances.pixels(500, 490, 256.0), 128.0 - 164.0 / 64.0);
        assert_eq!(advances.pixels(500, 0, 256.0), 0.0);
    }

    #[test]
    fn lines_are_whole_64ths_high() {
        let factors = factors(2048, 2288, false);
        assert_eq!(factors.line_part(1854.0, 16.0), 830.0 / 64.0);
        assert_eq!(factors.line_part(-434.0, 16.0), -194.0 / 64.0);
        assert_eq!(factors.line_part(1854.0, 0.0), 0.0);
    }

    #[test]
    fn huge_fonts_do_no_harm() {
        let advances = factors(16, 65535, true);
        assert_eq!(advances.pixels(1, i32::MIN, 1e30).signum(), -1.0);
        let advances = factors(65535, 1, true);
        assert!(advances.pixels(65535, i32::MAX, f32::MAX).is_infinite());
    }
}
