//! The points of glyphs as `FreeType` reads them from a font, at the size that
//! libass shapes text at.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use harfrust::Font;
use read_fonts::model::glyph::outline::OutlineGlyph;
use read_fonts::tables::glyf::outline::{Outline, Scale26Dot6};
use read_fonts::types::GlyphId;

use super::cff_outline;
use super::glyph_outline::{Kind, OutlinePoint};
use super::glyph_variations::GlyphVariations;
use super::shaping_fonts::StyledFont;
use super::style_place::StylePlace;

/// The contours of `glyph` of `font`, where a font unit is `factor` 65536ths of
/// a step, or `None` when the font has no outline for it.
pub(super) fn contours(
    font: &StyledFont,
    glyph: u16,
    factor: i64,
) -> Option<Vec<Vec<OutlinePoint>>> {
    let (id, place) = (GlyphId::from(glyph), font.place.as_ref());
    match font.rules.outline_glyphs().get(id)? {
        OutlineGlyph::Cff(glyph) => cff_outline::contours(&glyph, place, factor),
        _ => truetype(&font.rules, place, id, factor),
    }
}

fn truetype(
    font: &Font,
    place: Option<&StylePlace>,
    glyph: GlyphId,
    factor: i64,
) -> Option<Vec<Vec<OutlinePoint>>> {
    let mut outline = Outline::<Scale26Dot6>::new();
    let scale = scale(factor)?;
    let variations = place.and_then(|place| GlyphVariations::of(font, glyph, place));
    let varied = variations
        .as_ref()
        .and_then(|variations| variations.applied_to(font));
    let loaded = match &varied {
        Some(varied) => outline.load_with(varied, glyph, &scale, None),
        None => outline.load_with(&font, glyph, &scale, None),
    };
    let loaded = loaded.ok()?;
    let mut points = loaded.points().iter().zip(loaded.flags());
    let mut taken = 0;
    let contours = loaded.contours().iter().map(|&last| {
        let count = (usize::from(last) + 1).saturating_sub(taken);
        taken += count;
        let points = points.by_ref().take(count);
        let points = points.map(|(at, flags)| OutlinePoint {
            x: at.x.to_bits(),
            y: at.y.to_bits(),
            kind: match (flags.is_on_curve(), flags.is_off_curve_cubic()) {
                (true, _) => Kind::On,
                (false, true) => Kind::Cubic,
                (false, false) => Kind::Conic,
            },
        });
        points.collect()
    });
    Some(contours.collect())
}

/// The scale that makes a font unit `factor` 65536ths of a step. It can only be
/// given as the height of an em in 64ths of a pixel and in font units, which
/// need not be those of the font. With one of these two it is exact for all
/// fonts whose lines are at least 64 units high.
fn scale(factor: i64) -> Option<Scale26Dot6> {
    let scales = [u16::MAX, u16::MAX - 1].map(|units| {
        let height = (factor * i64::from(units) + 0x8000) >> 16;
        Scale26Dot6::new(Some(height as f32 / 64.0), units)
    });
    let off = |scale: &Scale26Dot6| (i64::from(scale.to_bits()) - factor).abs();
    scales.into_iter().min_by_key(off)
}

#[cfg(test)]
mod tests {
    use super::super::shaping_fonts::StyledFont;
    use super::super::test_font::{build_with_boxes, build_with_points, fvar, with_tables};
    use super::super::test_variations::{gvar, Move};
    use super::{contours, scale, Kind, OutlinePoint};

    fn outline(points: &[(i32, i32, Kind)]) -> Vec<OutlinePoint> {
        let point = |&(x, y, kind): &(i32, i32, Kind)| OutlinePoint { x, y, kind };
        points.iter().map(point).collect()
    }

    /// Two of the points on the curve are in the middle of two control points,
    /// where a font can leave them out. This one leaves out two others.
    #[test]
    fn points_are_those_that_the_font_has() {
        let points = [
            (0, 5, true),
            (0, 0, false),
            (5, 0, true),
            (11, 0, false),
            (11, 10, false),
            (0, 10, false),
        ];
        let font = StyledFont::read(build_with_points(&points), 0).expect("font");
        let expected = points.map(|(x, y, on)| {
            let kind = if on { Kind::On } else { Kind::Conic };
            (2 * i32::from(x), 2 * i32::from(y), kind)
        });
        let read = contours(&font, 1, 2 << 16).expect("outline");
        assert_eq!(read, [outline(&expected)]);
    }

    /// `FreeType` moves this one, too. Nothing but the metrics says 30.
    #[test]
    fn glyphs_start_where_their_metrics_say() {
        let edges = |bearing: u8| {
            let mut font = build_with_boxes(1, &[], &[], None, &[[10, 0, 110, 500]]);
            let metrics = font.windows(4).position(|bytes| bytes == [0, 100, 0, 10]);
            font[metrics.expect("hmtx") + 3] = bearing;
            let font = StyledFont::read(font, 0).expect("font");
            let read = contours(&font, 0, 1 << 16).expect("outline");
            let places = || read[0].iter().map(|point| point.x);
            (places().min(), places().max())
        };
        assert_eq!(edges(10), (Some(10), Some(110)));
        assert_eq!(edges(30), (Some(30), Some(130)));
    }

    /// The left edge of glyph 1 of a font in 64ths of a unit, in a style at 0.3.
    /// It is a box at 0, or has the box of glyph 0 as its `part`.
    fn left_edge(part: bool, moves: [&[Move]; 2]) -> i32 {
        let boxes = [[0, 0, 100, 500], [0, 0, 7, 7]];
        let mut font = build_with_boxes(2, &[], &[], None, &boxes);
        if part {
            let words = |words: &[i16]| -> Vec<u8> {
                words.iter().flat_map(|word| word.to_be_bytes()).collect()
            };
            let last = words(&[1, 0, 0, 7, 7, 3, 0]);
            let last = font.windows(last.len()).position(|bytes| bytes == last);
            let glyph = words(&[-1, 0, 0, 7, 7, 3, 0, 0, 0]);
            let last = last.expect("glyph");
            font[last..last + glyph.len()].copy_from_slice(&glyph);
        }
        let fvar = fvar((*b"wght", [100, 400, 900]), &[(256, 550)]);
        let font = with_tables(&font, &[(*b"fvar", fvar), gvar(&moves)]);
        let font = StyledFont::read(font, 1 << 16).expect("font");
        let read = contours(&font, 1, 64 << 16).expect("outline");
        read[0].iter().map(|point| point.x).min().expect("points")
    }

    /// `way` thousands of units in 64ths.
    fn moved(way: f64) -> i32 {
        (way * 64_000.0).round() as i32
    }

    const SHARED: Move = ([0.0, 1.0, 1.0], 4, (1000, 0));
    const REGION: Move = ([0.125, 0.25, 0.375], 4, (1000, 0));

    /// 0.3 is 4915.2 16384ths, or 19661 65536ths but for the rounding.
    #[test]
    fn styles_between_two_masters_are_exact() {
        let edge = |moves: &[Move]| left_edge(false, [&[], moves]);
        let part_of_region = (0.375 - 0.300_003) / 0.125;
        assert_eq!(edge(&[]), 0);
        assert_eq!(edge(&[SHARED]), moved(0.300_003));
        assert_eq!(edge(&[REGION]), moved(part_of_region));
        assert_eq!(edge(&[SHARED, REGION]), moved(0.300_003 + part_of_region));
        assert_eq!(edge(&[([0.5, 1.0, 1.0], 4, (1000, 0))]), 0);
    }

    #[test]
    fn parts_of_glyphs_move_with_them() {
        let place: Move = ([0.0, 0.5, 1.0], 1, (1000, 0));
        let both = left_edge(true, [&[SHARED], &[place]]);
        assert_eq!(both, moved(0.300_003) + moved(0.600_006));
    }

    #[test]
    fn scales_are_exact() {
        for height in 64..=1 << 16 {
            let factor = ((16_384_i64 << 16) + height / 2) / height;
            let scale = scale(factor).expect("scale");
            assert_eq!(i64::from(scale.to_bits()), factor, "{height}");
        }
    }
}
