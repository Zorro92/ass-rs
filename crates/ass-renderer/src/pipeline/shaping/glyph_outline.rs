//! Glyph outlines as FreeType keeps them: whole-number points on and off the
//! curves. Being whole, a point depends on every step before it, so the steps
//! are the ones libass has FreeType do.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use read_fonts::types::GlyphId;
use smallvec::SmallVec;
use tiny_skia::{Path, PathBuilder};

use super::font_outline::contours;
use super::shaping_fonts::StyledFont;

/// The furthest from the origin that libass draws a point of a glyph. One
/// with a point beyond it is not drawn (`OUTLINE_MAX`).
const FURTHEST: u32 = (1 << 28) - 1;

/// What a point of an outline is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// The curve goes through it.
    On,
    /// The control point of a quadratic curve. Between two in a row the curve
    /// goes through their middle.
    Conic,
    /// One of the two control points of a cubic curve.
    Cubic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct OutlinePoint {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) kind: Kind,
}

/// The outline of a glyph with its origin at `(0, 0)` and y pointing up, in
/// 64ths of a pixel at the size that libass shapes text at. Every contour is
/// closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GlyphOutline {
    pub(super) contours: Vec<Vec<OutlinePoint>>,
}

impl GlyphOutline {
    /// The outline of `glyph`, where a font unit is `factor` 65536ths of a unit,
    /// or `None` for a glyph without ink.
    pub(super) fn of(font: &StyledFont, glyph: GlyphId, factor: i64) -> Option<Self> {
        let contours = contours(font, glyph, factor)?;
        let is_near = |place: i32| place.unsigned_abs() <= FURTHEST;
        let mut points = contours.iter().flatten().peekable();
        points.peek()?;
        points
            .all(|point| is_near(point.x) && is_near(point.y))
            .then_some(Self { contours })
    }

    /// Move every point to the right by `slant` of its height.
    pub(super) fn slant(&mut self, slant: f64) {
        for point in self.contours.iter_mut().flatten() {
            point.x += (f64::from(point.y) * slant).round() as i32;
        }
    }

    /// The outline as a path with y pointing down, as `ass_outline_convert`
    /// makes it: contours of one or two points are left out, and the middle of
    /// two control points is a whole-number point too.
    pub(super) fn path(&self) -> Option<Path> {
        let count = self.contours.iter().map(Vec::len).sum::<usize>();
        let mut builder = PathBuilder::with_capacity(count + self.contours.len(), count * 2);
        for contour in &self.contours {
            if contour.len() > 2 {
                add_contour(contour, &mut builder);
            }
        }
        builder.finish()
    }
}

fn add_contour(points: &[OutlinePoint], builder: &mut PathBuilder) {
    let on = |point: &OutlinePoint| point.kind == Kind::On;
    let (start, points) = match points {
        [first, rest @ ..] if on(first) => (place(*first), rest),
        [rest @ .., last] if on(last) => (place(*last), rest),
        [first, .., last] => (middle(place(*last), place(*first)), points),
        _ => return,
    };
    builder.move_to(start.0 as f32, start.1 as f32);
    let mut controls = SmallVec::<[(i32, i32); 2]>::new();
    for point in points {
        let to = place(*point);
        match (point.kind, controls.first()) {
            (Kind::On, _) => {
                add_segment(&controls, to, builder);
                controls.clear();
            }
            (Kind::Conic, Some(&control)) => {
                add_segment(&controls, middle(control, to), builder);
                controls.clear();
                controls.push(to);
            }
            (Kind::Conic, None) | (Kind::Cubic, _) => controls.push(to),
        }
    }
    if !controls.is_empty() {
        add_segment(&controls, start, builder);
    }
    builder.close();
}

const fn place(point: OutlinePoint) -> (i32, i32) {
    (point.x, -point.y)
}

const fn middle(a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    ((a.0 + b.0) >> 1, (a.1 + b.1) >> 1)
}

fn add_segment(controls: &[(i32, i32)], to: (i32, i32), builder: &mut PathBuilder) {
    let float = |(x, y): (i32, i32)| (x as f32, y as f32);
    let to = float(to);
    match *controls {
        [] => builder.line_to(to.0, to.1),
        [control] => {
            let control = float(control);
            builder.quad_to(control.0, control.1, to.0, to.1);
        }
        [first, second, ..] => {
            let (first, second) = (float(first), float(second));
            builder.cubic_to(first.0, first.1, second.0, second.1, to.0, to.1);
        }
    }
}

#[cfg(test)]
mod tests {
    use read_fonts::types::GlyphId;
    use tiny_skia::{PathSegment, Point};

    use super::super::shaping_fonts::StyledFont;
    use super::super::test_font::build_with_boxes;
    use super::{GlyphOutline, Kind, OutlinePoint};

    fn outline(points: &[(i32, i32, Kind)]) -> GlyphOutline {
        let point = |&(x, y, kind): &(i32, i32, Kind)| OutlinePoint { x, y, kind };
        GlyphOutline {
            contours: vec![points.iter().map(point).collect()],
        }
    }

    fn segments(outline: &GlyphOutline) -> Vec<PathSegment> {
        outline.path().expect("path").segments().collect()
    }

    fn point(x: i32, y: i32) -> Point {
        Point::from_xy(x as f32, y as f32)
    }

    /// A unit is 16.384 steps when the lines of the font are 1000 units high.
    #[test]
    fn points_are_whole_64ths_at_the_shaping_size() {
        let font = build_with_boxes(1, &[], &[], None, &[[1, 0, 101, 500]]);
        let font = StyledFont::read(font, 0).expect("font");
        let factor = (16.384 * 65_536.0_f64).round() as i64;
        let outline = GlyphOutline::of(&font, GlyphId::NOTDEF, factor).expect("outline");
        let bounds = outline.path().expect("path").bounds();
        let edges = [bounds.left(), bounds.right(), bounds.top()];
        assert_eq!(edges, [16.0, 1655.0, -8192.0]);
    }

    /// At this scale the last one is 2^28 steps from the origin.
    #[test]
    fn glyphs_with_points_too_far_away_have_no_outline() {
        let boxes = [[0; 4], [0, 0, 32_767, 9], [0, 0, 9, 16_384]];
        let font = build_with_boxes(3, &[], &[], None, &boxes);
        let font = StyledFont::read(font, 0).expect("font");
        let is_drawn =
            |glyph, factor| GlyphOutline::of(&font, GlyphId::new(glyph), factor).is_some();
        assert_eq!(
            [0, 1, 2].map(|glyph| is_drawn(glyph, 8192 << 16)),
            [false, true, true]
        );
        assert_eq!(
            [1, 2].map(|glyph| is_drawn(glyph, 16_384 << 16)),
            [false, false]
        );
    }

    #[test]
    fn a_middle_is_rounded_to_the_left_and_up() {
        let all_off = [(1, 2), (4, 2), (4, 7), (-2, 7)].map(|(x, y)| (x, y, Kind::Conic));
        let expected = [
            PathSegment::MoveTo(point(-1, -5)),
            PathSegment::QuadTo(point(1, -2), point(2, -2)),
            PathSegment::QuadTo(point(4, -2), point(4, -5)),
            PathSegment::QuadTo(point(4, -7), point(1, -7)),
            PathSegment::QuadTo(point(-2, -7), point(-1, -5)),
            PathSegment::Close,
        ];
        assert_eq!(segments(&outline(&all_off)), expected);
    }

    #[test]
    fn a_contour_starts_at_a_point_on_it() {
        let points = [(5, 5, Kind::Conic), (9, 0, Kind::On), (0, 0, Kind::On)];
        let expected = [
            PathSegment::MoveTo(point(0, 0)),
            PathSegment::QuadTo(point(5, -5), point(9, 0)),
            PathSegment::Close,
        ];
        assert_eq!(segments(&outline(&points)), expected);
    }

    #[test]
    fn cubic_curves_have_two_control_points() {
        let points = [
            (0, 0, Kind::On),
            (0, 4, Kind::Cubic),
            (8, 4, Kind::Cubic),
            (8, 0, Kind::On),
            (6, -3, Kind::Cubic),
            (2, -3, Kind::Cubic),
        ];
        let expected = [
            PathSegment::MoveTo(point(0, 0)),
            PathSegment::CubicTo(point(0, -4), point(8, -4), point(8, 0)),
            PathSegment::CubicTo(point(6, 3), point(2, 3), point(0, 0)),
            PathSegment::Close,
        ];
        assert_eq!(segments(&outline(&points)), expected);
    }

    #[test]
    fn contours_of_two_points_are_left_out() {
        let curve = outline(&[(0, 0, Kind::On), (9, 9, Kind::Conic)]);
        assert_eq!(curve.path(), None);
    }

    #[test]
    fn a_slant_moves_points_by_whole_units() {
        let mut slanted = outline(&[(0, 0, Kind::On), (5, 7, Kind::On), (5, -7, Kind::On)]);
        slanted.slant(0.5);
        let expected = [(0, 0, Kind::On), (9, 7, Kind::On), (1, -7, Kind::On)];
        assert_eq!(slanted, outline(&expected));
    }
}
