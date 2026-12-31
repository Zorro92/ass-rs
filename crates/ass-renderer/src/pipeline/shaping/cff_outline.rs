//! The points of glyphs of fonts with cubic curves (`CFF` and `CFF2`) as
//! `FreeType` reads them: in whole font units, and without lines that go
//! nowhere, which are told apart before anything is rounded.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use read_fonts::model::glyph::outline::cff::CffGlyph;
use read_fonts::ps::charstring::CommandSink;
use read_fonts::ps::Transform;
use read_fonts::types::{F2Dot14, Fixed};

use super::glyph_outline::{Kind, OutlinePoint};
use super::style_place::StylePlace;

/// The contours of `glyph` at `place`, or at the rounded place of its font when
/// there is none, where a font unit is `factor` 65536ths of a step.
pub(super) fn contours(
    glyph: &CffGlyph<'_>,
    place: Option<&StylePlace>,
    factor: i64,
) -> Option<Vec<Vec<OutlinePoint>>> {
    let mut drawn = match place {
        Some(place) => Drawn::at(glyph, place.axes()),
        None => Drawn::read(glyph, glyph.normalized_coords()),
    }?;
    let transform = glyph.cff_font().transform(glyph.subfont(), None);
    let contours = drawn.contours.iter_mut().filter_map(|contour| {
        contour.leave_out_empty_lines();
        let points = contour.0.iter();
        let points = points.map(|point| point.scaled(&transform, factor));
        (contour.0.len() > 1).then(|| points.collect())
    });
    Some(contours.collect())
}

/// A point in font units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DrawnPoint {
    at: [Fixed; 2],
    kind: Kind,
}

impl DrawnPoint {
    /// The point in whole font units, moved by the matrix of the font, in steps
    /// of which a unit has `factor` 65536ths.
    fn scaled(self, transform: &Transform, factor: i64) -> OutlinePoint {
        let [x, y] = self.at.map(|place| Fixed::from_bits(place.to_bits() >> 16));
        let (x, y) = transform.matrix.transform(x, y);
        let steps = |units: Fixed| {
            let units = match transform.scale {
                Some(scale) => f64::from((units * scale).to_bits()) / 64.0,
                None => f64::from(units.to_bits()),
            };
            (units * factor as f64 / 65_536.0).round() as i32
        };
        OutlinePoint {
            x: steps(x),
            y: steps(y),
            kind: self.kind,
        }
    }
}

/// The points of a contour, and what each is.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Contour(Vec<DrawnPoint>);

impl Contour {
    /// Leave out the ends of lines to where the contour already is, and a last
    /// point where the first one is, which only closes the contour. `FreeType`
    /// compares places in 1024ths of a unit.
    fn leave_out_empty_lines(&mut self) {
        for place in self.0.iter_mut().flat_map(|point| &mut point.at) {
            let place_1024 = *place * Fixed::from_bits(1 << 10);
            *place = Fixed::from_bits(place_1024.to_bits() << 6);
        }
        self.0
            .dedup_by(|point, before| *point == *before && point.kind == Kind::On);
        if self.0.len() > 1 && self.0.first() == self.0.last() {
            self.0.pop();
        }
    }
}

/// What the commands of a glyph draw.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Drawn {
    contours: Vec<Contour>,
}

impl Drawn {
    /// What `glyph` draws at `place`. It can only be read at places that are
    /// whole 16384ths. Between two of them, points move evenly.
    fn at(glyph: &CffGlyph<'_>, place: &[Fixed]) -> Option<Self> {
        let below = place
            .iter()
            .map(|at| F2Dot14::from_bits((at.to_bits() >> 2) as i16));
        let mut below: Vec<_> = below.collect();
        let start = Self::read(glyph, &below)?;
        let mut drawn = start.clone();
        for (axis, at) in place.iter().enumerate() {
            let quarters = at.to_bits() & 3;
            if quarters != 0 {
                let place = below[axis];
                below[axis] = F2Dot14::from_bits(place.to_bits() + 1);
                let end = Self::read(glyph, &below)?;
                below[axis] = place;
                drawn.move_along(&start, &end, quarters)?;
            }
        }
        Some(drawn)
    }

    fn read(glyph: &CffGlyph<'_>, place: &[F2Dot14]) -> Option<Self> {
        let mut drawn = Self::default();
        let (font, id) = (glyph.cff_font(), glyph.glyph());
        font.evaluate_charstring(glyph.subfont(), id, place, &mut drawn)
            .ok()?;
        Some(drawn)
    }

    /// Move every point by this many `quarters` of the way from where it is in
    /// `start` to where it is in `end`.
    fn move_along(&mut self, start: &Self, end: &Self, quarters: i32) -> Option<()> {
        let places = |drawn: &Self| {
            let points = drawn.contours.iter().flat_map(|contour| &contour.0);
            points.flat_map(|point| point.at).collect::<Vec<_>>()
        };
        let (start, end) = (places(start), places(end));
        let points = self.contours.iter_mut().flat_map(|contour| &mut contour.0);
        let moved = points.flat_map(|point| &mut point.at);
        if start.len() != end.len() {
            return None;
        }
        for (place, (from, to)) in moved.zip(start.into_iter().zip(end)) {
            let way = i64::from(to.to_bits()) - i64::from(from.to_bits());
            let way = Fixed::from_bits((way * i64::from(quarters) / 4) as i32);
            *place = place.wrapping_add(way);
        }
        Some(())
    }

    fn add(&mut self, x: Fixed, y: Fixed, kind: Kind) {
        if let Some(contour) = self.contours.last_mut() {
            contour.0.push(DrawnPoint { at: [x, y], kind });
        }
    }
}

impl CommandSink for Drawn {
    fn move_to(&mut self, x: Fixed, y: Fixed) {
        self.contours.push(Contour::default());
        self.add(x, y, Kind::On);
    }

    fn line_to(&mut self, x: Fixed, y: Fixed) {
        self.add(x, y, Kind::On);
    }

    fn curve_to(&mut self, x1: Fixed, y1: Fixed, x2: Fixed, y2: Fixed, x: Fixed, y: Fixed) {
        self.add(x1, y1, Kind::Cubic);
        self.add(x2, y2, Kind::Cubic);
        self.add(x, y, Kind::On);
    }

    fn close(&mut self) {}
}

#[cfg(test)]
mod tests {
    use read_fonts::types::GlyphId;

    use super::super::font_outline::contours;
    use super::super::glyph_outline::Kind;
    use super::super::shaping_fonts::StyledFont;
    use super::super::test_font::{build_with_cff2, fvar, with_tables};
    use super::super::test_variations::{cff2, Region};

    /// Adds to each of so many numbers what the style makes of another one.
    const BLEND: i16 = 16;
    const MOVE: i16 = 21;
    const LINE: i16 = 5;
    const CURVE: i16 = 8;

    /// The commands of a glyph: numbers followed by what is done with them.
    fn charstring(commands: &[(&[i16], &[i16])]) -> Vec<u8> {
        let number = |number: &i16| [&[28], &number.to_be_bytes()[..]].concat();
        let commands = commands.iter().map(|(numbers, operators)| {
            let mut bytes: Vec<u8> = numbers.iter().flat_map(number).collect();
            bytes.extend(operators.iter().map(|&operator| operator as u8));
            bytes
        });
        commands.flatten().collect()
    }

    /// The points of a glyph in a style that has this `weight` between 400 and
    /// 900, where it changes most.
    fn points(charstring: &[u8], region: Region, weight: i16) -> Vec<Vec<(i32, i32, Kind)>> {
        let fvar = fvar((*b"wght", [400, 400, 900]), &[(256, weight)]);
        let tables = [(*b"fvar", fvar), cff2(charstring, region)];
        let font = with_tables(&build_with_cff2(&[]), &tables);
        let font = StyledFont::read(font, 1 << 16).expect("font");
        let read = contours(&font, GlyphId::NOTDEF, 1 << 16).expect("outline");
        let point = |contour: Vec<super::OutlinePoint>| {
            let points = contour.iter().map(|point| (point.x, point.y, point.kind));
            points.collect()
        };
        read.into_iter().map(point).collect()
    }

    /// 0.3 is less than halfway between 4915 and 4916 16384ths, with which the
    /// points would be at 299 and 300 or at 300 and 301.
    #[test]
    fn styles_between_two_masters_are_exact() {
        let glyph = charstring(&[
            (&[0, 0, 1000, 0, 2], &[BLEND]),
            (&[], &[MOVE]),
            (&[50, 0], &[LINE]),
            (&[0, 0, 0, 1004, 2], &[BLEND]),
            (&[], &[LINE]),
        ]);
        let expected = [(300, 0, Kind::On), (350, 0, Kind::On), (350, 301, Kind::On)];
        assert_eq!(points(&glyph, [0.0, 1.0, 1.0], 550), [expected]);
    }

    /// The first side is drawn in two parts, and so is the last one.
    #[test]
    fn only_lines_that_go_nowhere_are_left_out() {
        let glyph = charstring(&[
            (&[0, 0], &[MOVE]),
            (&[10, 0], &[LINE]),
            (&[0, 0, 1, 0, 2], &[BLEND, LINE]),
            (&[0, 10], &[LINE]),
            (&[-10, -10], &[LINE]),
        ]);
        let corners = |places: &[(i32, i32)]| {
            let points = places.iter().map(|&(x, y)| (x, y, Kind::On));
            [points.collect::<Vec<_>>()]
        };
        let region = [0.0, 1.0, 1.0];
        let whole = corners(&[(0, 0), (10, 0), (10, 10)]);
        assert_eq!(points(&glyph, region, 400), whole);
        let parts = corners(&[(0, 0), (10, 0), (10, 0), (10, 10), (0, 0)]);
        assert_eq!(points(&glyph, region, 550), parts);
    }

    #[test]
    fn a_point_that_closes_a_curve_is_left_out() {
        let glyph = charstring(&[
            (&[0, 0], &[MOVE]),
            (&[0, 3, 5, 0, 0, -3], &[CURVE]),
            (&[-5, 0], &[LINE]),
            (&[20, 0], &[MOVE]),
        ]);
        let expected = [
            (0, 0, Kind::On),
            (0, 3, Kind::Cubic),
            (5, 3, Kind::Cubic),
            (5, 0, Kind::On),
        ];
        assert_eq!(points(&glyph, [0.0, 1.0, 1.0], 400), [expected]);
    }
}
