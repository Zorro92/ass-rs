//! The points of glyphs as `FreeType` reads them from a font, at the size that
//! libass shapes text at.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use read_fonts::model::glyph::outline::OutlineGlyph;
use read_fonts::tables::glyf::outline::{Outline, Scale, Scale26Dot6};
use read_fonts::types::GlyphId;
use read_fonts::TableProvider;

use super::cff_outline;
use super::glyph_outline::{Kind, OutlinePoint};
use super::glyph_variations::GlyphVariations;
use super::shaping_fonts::StyledFont;

/// The contours of `glyph` of `font`, where a font unit is `factor` 65536ths of
/// a step, or `None` when the font has no outline for it.
pub(super) fn contours(
    font: &StyledFont,
    glyph: GlyphId,
    factor: i64,
) -> Option<Vec<Vec<OutlinePoint>>> {
    match font.rules.outline_glyphs().get(glyph)? {
        OutlineGlyph::Cff(glyph) => cff_outline::contours(&glyph, font.place.as_ref(), factor),
        _ => Some(points(&load(font, glyph, &scale(factor)?)?)),
    }
}

/// How far the next glyph is from the outline of `glyph` of `font` in steps, or
/// `None` when only the width of the glyph says that. The two ends are rounded
/// on their own, and styles move them by parts of a font unit.
pub(super) fn length(font: &StyledFont, glyph: GlyphId, factor: i64) -> Option<i64> {
    font.rules.tables().glyf().ok()?;
    let loaded = load(font, glyph, &scale(factor)?)?;
    Some(loaded.adjusted_advance_width().to_bits().into())
}

/// The outline that a TrueType `font` has for `glyph` at this `scale`.
pub(super) fn load<S: Scale>(font: &StyledFont, glyph: GlyphId, scale: &S) -> Option<Outline<S>> {
    let mut outline = Outline::new();
    let place = font.place.as_ref();
    let font = &font.rules;
    let variations = place.and_then(|place| GlyphVariations::of(font, glyph, place));
    let varied = variations
        .as_ref()
        .and_then(|variations| variations.applied_to(font));
    match &varied {
        Some(varied) => outline.load_with(varied, glyph, scale, None),
        None => outline.load_with(&font, glyph, scale, None),
    }
    .ok()?;
    Some(outline)
}

fn points(loaded: &Outline<Scale26Dot6>) -> Vec<Vec<OutlinePoint>> {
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
    contours.collect()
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
    use super::super::test_font::{
        build_with_boxes, build_with_points, fvar, make_composite, with_tables,
    };
    use super::super::test_variations::{gvar, Move};
    use super::{contours, length, scale, GlyphId, Kind, OutlinePoint};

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
        let read = contours(&font, GlyphId::new(1), 2 << 16).expect("outline");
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
            let read = contours(&font, GlyphId::NOTDEF, 1 << 16).expect("outline");
            let places = || read[0].iter().map(|point| point.x);
            (places().min(), places().max())
        };
        assert_eq!(edges(10), (Some(10), Some(110)));
        assert_eq!(edges(30), (Some(30), Some(130)));
    }

    /// The style at 0.3 of `font`, whose glyphs have these `moves`.
    fn style(font: &[u8], moves: [&[Move]; 2]) -> StyledFont {
        let fvar = fvar((*b"wght", [100, 400, 900]), &[(256, 550)]);
        let font = with_tables(font, &[(*b"fvar", fvar), gvar(&moves)]);
        StyledFont::read(font, 1 << 16).expect("font")
    }

    /// The left edge of glyph 1 of a font in 64ths of a unit, in a style at 0.3.
    /// It is a box at 0, or has the box of glyph 0 as its `part`.
    fn left_edge(part: bool, moves: [&[Move]; 2]) -> i32 {
        let boxes = [[0, 0, 100, 500], [0, 0, 7, 7]];
        let mut font = build_with_boxes(2, &[], &[], None, &boxes);
        if part {
            make_composite(&mut font, 0);
        }
        let read = contours(&style(&font, moves), GlyphId::new(1), 64 << 16).expect("outline");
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

    /// The glyph is 100 units wide. Its left end is at -1 when its bearing is one
    /// more than the left edge of its box.
    #[test]
    fn ends_of_glyphs_are_rounded_on_their_own() {
        let length = |bearing: u8| {
            let mut font = build_with_boxes(1, &[], &[], None, &[[10, 0, 110, 500]]);
            let metrics = font.windows(4).position(|bytes| bytes == [0, 100, 0, 10]);
            font[metrics.expect("hmtx") + 3] = bearing;
            let font = StyledFont::read(font, 0).expect("font");
            length(&font, GlyphId::NOTDEF, 0x8000)
        };
        assert_eq!(length(10), Some(50));
        assert_eq!(length(11), Some(51));
    }

    /// The ends of a glyph come after its points. Here the first changes move
    /// both ends, and the second ones move the left end back. The glyphs are 100
    /// and 200 units wide without them.
    #[test]
    fn styles_change_lengths_by_parts_of_units() {
        let length = |points: u8, by: i16| {
            let moves: [Move; 2] = [
                ([0.0, 1.0, 1.0], points + 2, (by, 0)),
                ([0.0, 1.0, 1.0], points + 1, (-by, 0)),
            ];
            let boxes = [[0, 0, 100, 500], [0; 4]];
            let font = build_with_boxes(2, &[], &[], None, &boxes);
            let glyph = u16::from(points == 0);
            let font = style(&font, [&moves, &moves]);
            let length = length(&font, glyph.into(), 64 << 16).expect("length");
            length as i32 - 64 * 100 * i32::from(glyph + 1)
        };
        assert_eq!(length(4, 1), 19);
        assert_eq!(length(4, 1000), moved(0.300_003));
        assert_eq!(length(0, 1000), moved(0.300_003));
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
