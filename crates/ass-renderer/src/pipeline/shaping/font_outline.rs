//! The points of glyphs as `FreeType` reads them from a font, at the size that
//! libass shapes text at.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use harfrust::Font;
use read_fonts::model::glyph::outline::{DrawMemory, DrawOptions, OutlineGlyph, PathSink};
use read_fonts::tables::glyf::outline::{Outline, Scale26Dot6};
use read_fonts::types::GlyphId;

use super::glyph_outline::{Kind, OutlinePoint};

/// The contours of `glyph` of `font`, where a font unit is `factor` 65536ths of
/// a step, or `None` when the font has no outline for it.
pub(super) fn contours(font: &Font, glyph: u16, factor: i64) -> Option<Vec<Vec<OutlinePoint>>> {
    let id = GlyphId::from(glyph);
    let glyph = font.outline_glyphs().get(id)?;
    if !matches!(glyph, OutlineGlyph::Cff(_)) {
        return truetype(font, id, factor);
    }
    let (mut drawn, options) = (FontUnits::default(), DrawOptions::new());
    glyph.draw(&options, DrawMemory::Scratch, &mut drawn).ok()?;
    Some(drawn.scaled(factor))
}

fn truetype(font: &Font, glyph: GlyphId, factor: i64) -> Option<Vec<Vec<OutlinePoint>>> {
    let mut outline = Outline::<Scale26Dot6>::new();
    let loaded = outline
        .load_with(&font, glyph, &scale(factor)?, None)
        .ok()?;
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

/// Contours in font units.
#[derive(Default)]
struct FontUnits(Vec<Contour>);

/// The points of a contour, and what each is.
type Contour = Vec<(f32, f32, Kind)>;

impl FontUnits {
    fn add(&mut self, x: f32, y: f32, kind: Kind) {
        if let Some(contour) = self.0.last_mut() {
            contour.push((x, y, kind));
        }
    }

    /// The contours where a unit is `factor` 65536ths of a step. A last point
    /// where the first one is only closes the contour.
    fn scaled(self, factor: i64) -> Vec<Vec<OutlinePoint>> {
        let whole = |units: f32| (f64::from(units) * factor as f64 / 65_536.0).round() as i32;
        let contours = self.0.into_iter().map(|mut contour| {
            if contour.len() > 1 && contour.first() == contour.last() {
                contour.pop();
            }
            let points = contour.into_iter().map(|(x, y, kind)| OutlinePoint {
                x: whole(x),
                y: whole(y),
                kind,
            });
            points.collect()
        });
        contours.collect()
    }
}

impl PathSink for FontUnits {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push([(x, y, Kind::On)].into());
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y, Kind::On);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.add(x1, y1, Kind::Conic);
        self.add(x, y, Kind::On);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.add(x1, y1, Kind::Cubic);
        self.add(x2, y2, Kind::Cubic);
        self.add(x, y, Kind::On);
    }

    fn close(&mut self) {}
}

#[cfg(test)]
mod tests {
    use harfrust::Font;
    use read_fonts::model::glyph::outline::PathSink;

    use super::super::test_font::{build_with_boxes, build_with_points};
    use super::{contours, scale, FontUnits, Kind, OutlinePoint};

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
        let font = Font::new(build_with_points(&points), 0).expect("font");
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
            let font = Font::new(font, 0).expect("font");
            let read = contours(&font, 0, 1 << 16).expect("outline");
            let places = || read[0].iter().map(|point| point.x);
            (places().min(), places().max())
        };
        assert_eq!(edges(10), (Some(10), Some(110)));
        assert_eq!(edges(30), (Some(30), Some(130)));
    }

    #[test]
    fn a_point_that_closes_a_curve_is_left_out() {
        let mut drawn = FontUnits::default();
        drawn.move_to(0.0, 0.0);
        drawn.curve_to(0.0, 3.0, 5.0, 3.0, 5.0, 0.0);
        drawn.line_to(3.0, -1.0);
        drawn.line_to(0.0, 0.0);
        drawn.close();
        let expected = [
            (0, 0, Kind::On),
            (0, 5, Kind::Cubic),
            (8, 5, Kind::Cubic),
            (8, 0, Kind::On),
            (5, -2, Kind::On),
        ];
        assert_eq!(drawn.scaled(3 << 15), [outline(&expected)]);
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
