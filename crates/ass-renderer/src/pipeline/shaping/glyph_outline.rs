//! Glyph outlines as FreeType keeps them: whole-number points on and off the
//! curves. Being whole, a point depends on every step before it, so the steps
//! are the ones libass has FreeType do.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use tiny_skia::{Path, PathBuilder};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

/// How far from the middle of two control points a point that the font leaves
/// out may be after `ttf_parser` has worked it out, in font units.
const MIDDLE_TOLERANCE: f32 = 0.01;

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
    /// The outline of `glyph`, where a font unit is `steps` units, or `None`
    /// for a glyph without ink.
    pub(super) fn of(face: &Face<'_>, glyph: GlyphId, steps: f64) -> Option<Self> {
        face.glyph_bounding_box(glyph)?;
        let mut contours = FontContours::default();
        face.outline_glyph(glyph, &mut contours);
        Some(contours.scaled(steps))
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
        let mut builder = PathBuilder::new();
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
    let mut controls: Vec<(i32, i32)> = Vec::with_capacity(2);
    for point in points {
        let to = place(*point);
        match (point.kind, controls.first()) {
            (Kind::On, _) => {
                add_segment(&controls, to, builder);
                controls.clear();
            }
            (Kind::Conic, Some(&control)) => {
                add_segment(&controls, middle(control, to), builder);
                controls = [to].into();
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

/// The contours that `ttf_parser` gives, in font units.
#[derive(Default)]
struct FontContours {
    contours: Vec<Vec<(f32, f32, Kind)>>,
}

impl FontContours {
    fn add(&mut self, x: f32, y: f32, kind: Kind) {
        if let Some(contour) = self.contours.last_mut() {
            contour.push((x, y, kind));
        }
    }

    /// The points that the font has, where a font unit is `steps` units.
    fn scaled(self, steps: f64) -> GlyphOutline {
        let whole = |units: f32| (f64::from(units) * steps).round() as i32;
        let contours = self.contours.into_iter().map(|contour| {
            let points = font_points(contour).into_iter();
            let scale = |(x, y, kind)| OutlinePoint {
                x: whole(x),
                y: whole(y),
                kind,
            };
            points.map(scale).collect()
        });
        GlyphOutline {
            contours: contours.collect(),
        }
    }
}

/// `contour` without the points that `ttf_parser` has added: the start once
/// more at the end, and the middles between control points.
fn font_points(mut contour: Vec<(f32, f32, Kind)>) -> Vec<(f32, f32, Kind)> {
    if contour.len() > 1 && contour.first() == contour.last() {
        contour.pop();
    }
    let count = contour.len();
    let is_middle = |at: usize| {
        let (before, after) = (contour[(at + count - 1) % count], contour[(at + 1) % count]);
        let point = contour[at];
        let near = |a: f32, middle: f32, b: f32| (a + b - 2.0 * middle).abs() < MIDDLE_TOLERANCE;
        (before.2, point.2, after.2) == (Kind::Conic, Kind::On, Kind::Conic)
            && near(before.0, point.0, after.0)
            && near(before.1, point.1, after.1)
    };
    let own = (0..count).filter(|&at| !is_middle(at));
    own.map(|at| contour[at]).collect()
}

impl OutlineBuilder for FontContours {
    fn move_to(&mut self, x: f32, y: f32) {
        self.contours.push([(x, y, Kind::On)].into());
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
    use tiny_skia::{PathSegment, Point};
    use ttf_parser::{Face, GlyphId, OutlineBuilder};

    use super::super::hinted_advance::HintedAdvances;
    use super::super::test_font::build_with_boxes;
    use super::super::FontMetrics;
    use super::{FontContours, GlyphOutline, Kind, OutlinePoint};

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

    /// The font's lines are 1000 units high, so at a size of 256 a unit is
    /// 16.384 steps.
    #[test]
    fn points_are_whole_64ths_at_the_shaping_size() {
        let font = build_with_boxes(1, &[], &[], None, &[[1, 0, 101, 500]]);
        let face = Face::parse(&font, 0).expect("face");
        let advances = HintedAdvances::of(&face, &FontMetrics::from_face(&face), 20.0.into());
        let outline = GlyphOutline::of(&face, GlyphId(0), advances.steps()).expect("outline");
        let bounds = outline.path().expect("path").bounds();
        let edges = [bounds.left(), bounds.right(), bounds.top()];
        assert_eq!(edges, [16.0, 1655.0, -8192.0]);
    }

    /// A contour of control points alone, which `ttf_parser` starts at the
    /// middle of the last and the first.
    #[test]
    fn points_that_the_font_leaves_out_are_not_kept() {
        let mut contours = FontContours::default();
        contours.move_to(0.0, 5.0);
        contours.quad_to(0.0, 0.0, 5.5, 0.0);
        contours.quad_to(11.0, 0.0, 11.0, 5.0);
        contours.quad_to(11.0, 10.0, 6.0, 10.0);
        contours.quad_to(0.0, 10.0, 0.0, 5.0);
        contours.close();
        let expected = [
            (0, 0, Kind::Conic),
            (22, 0, Kind::Conic),
            (22, 20, Kind::Conic),
            (12, 20, Kind::On),
            (0, 20, Kind::Conic),
        ];
        assert_eq!(contours.scaled(2.0), outline(&expected));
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
