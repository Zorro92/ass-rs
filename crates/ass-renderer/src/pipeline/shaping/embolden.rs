//! Making the strokes of an outline heavier.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use tiny_skia::{Path, PathBuilder, PathSegment, Point};

/// How much further than its edges a corner may move: the usual miter limit.
/// Sharper corners move less.
const MITER_LIMIT: f32 = 4.0;

/// `outline` (closed contours, y pointing down) with its edges moved outwards
/// by half of `strength`, and all of it moved to the right and up by as much.
/// So it grows by `strength` in both directions, and its left and bottom
/// edges stay.
pub(super) fn embolden(outline: &Path, strength: f32) -> Option<Path> {
    let contours = contours(outline);
    let area: f32 = contours.iter().map(Contour::area).sum();
    let half = strength / 2.0;
    let mut builder = PathBuilder::new();
    for contour in &contours {
        let moved = |i: usize| {
            let corner = contour.points[i];
            let shift = contour.corner_shift(i);
            let reach = half * area.signum();
            Point::from_xy(
                shift.x.mul_add(reach, corner.x) + half,
                shift.y.mul_add(reach, corner.y) - half,
            )
        };
        contour.build(moved, &mut builder);
    }
    builder.finish()
}

/// A closed contour: its points with the control points of its curves among
/// them, and how many of them each segment adds.
#[derive(Default)]
struct Contour {
    points: Vec<Point>,
    segments: Vec<usize>,
}

fn contours(outline: &Path) -> Vec<Contour> {
    let mut contours: Vec<Contour> = Vec::new();
    for segment in outline.segments() {
        let points = match segment {
            PathSegment::MoveTo(start) => {
                contours.push(Contour {
                    points: [start].into(),
                    segments: Vec::new(),
                });
                continue;
            }
            PathSegment::LineTo(end) => [Some(end), None, None],
            PathSegment::QuadTo(control, end) => [Some(control), Some(end), None],
            PathSegment::CubicTo(first, second, end) => [Some(first), Some(second), Some(end)],
            PathSegment::Close => continue,
        };
        if let Some(contour) = contours.last_mut() {
            let before = contour.points.len();
            contour.points.extend(points.into_iter().flatten());
            contour.segments.push(contour.points.len() - before);
        }
    }
    contours
}

impl Contour {
    /// Twice the area within the points, negative if they run anticlockwise.
    /// The holes of a glyph run the other way than what they are in.
    fn area(&self) -> f32 {
        let next = self.points.iter().cycle().skip(1);
        let edges = self.points.iter().zip(next);
        edges.map(|(a, b)| a.x * b.y - b.x * a.y).sum()
    }

    /// How far point `i` moves when the edges of a clockwise contour move
    /// outwards by one.
    fn corner_shift(&self, i: usize) -> Point {
        let (before, after) = self.points.split_at(i);
        let corner = after[0];
        let direction = |from: Point, to: Point| {
            let mut direction = to - from;
            direction.normalize().then_some(direction)
        };
        let mut next = after.iter().chain(before);
        let mut last = before.iter().rev().chain(after.iter().rev());
        let (Some(from), Some(to)) = (
            last.find_map(|point| direction(*point, corner)),
            next.find_map(|point| direction(corner, *point)),
        ) else {
            return Point::zero();
        };
        let sharpness = (1.0 + from.dot(to)).max(2.0 / (MITER_LIMIT * MITER_LIMIT));
        Point::from_xy((from.y + to.y) / sharpness, -(from.x + to.x) / sharpness)
    }

    /// Add the contour with its points at `moved`.
    fn build(&self, moved: impl Fn(usize) -> Point, builder: &mut PathBuilder) {
        let start = moved(0);
        builder.move_to(start.x, start.y);
        let mut at = 1;
        for &count in &self.segments {
            let end = moved(at + count - 1);
            match count {
                1 => builder.line_to(end.x, end.y),
                2 => {
                    let control = moved(at);
                    builder.quad_to(control.x, control.y, end.x, end.y);
                }
                _ => {
                    let (first, second) = (moved(at), moved(at + 1));
                    builder.cubic_to(first.x, first.y, second.x, second.y, end.x, end.y);
                }
            }
            at += count;
        }
        builder.close();
    }
}

#[cfg(test)]
mod tests {
    use super::embolden;
    use tiny_skia::{Path, PathBuilder, PathSegment, Point};

    /// A path of polygons.
    fn polygons(polygons: &[&[(f32, f32)]]) -> Path {
        let mut builder = PathBuilder::new();
        for points in polygons {
            builder.move_to(points[0].0, points[0].1);
            for point in &points[1..] {
                builder.line_to(point.0, point.1);
            }
            builder.close();
        }
        builder.finish().expect("path")
    }

    fn assert_points(path: &Path, expected: &[(f32, f32)]) {
        let near = |(a, b): (&Point, &(f32, f32))| (a.x - b.0).abs() + (a.y - b.1).abs() < 1e-3;
        let points = path.points();
        assert_eq!(points.len(), expected.len(), "{points:?}");
        assert!(points.iter().zip(expected).all(near), "{points:?}");
    }

    const OUTER: [(f32, f32); 4] = [(0.0, 0.0), (20.0, 0.0), (20.0, -20.0), (0.0, -20.0)];
    const HOLE: [(f32, f32); 4] = [(5.0, -5.0), (5.0, -15.0), (15.0, -15.0), (15.0, -5.0)];

    fn reversed<const N: usize>(mut points: [(f32, f32); N]) -> [(f32, f32); N] {
        points.reverse();
        points
    }

    #[test]
    fn edges_move_out_and_holes_shrink() {
        let outer = [(0.0, 0.0), (22.0, 0.0), (22.0, -22.0), (0.0, -22.0)];
        let hole = [(7.0, -7.0), (7.0, -15.0), (15.0, -15.0), (15.0, -7.0)];
        let bold = embolden(&polygons(&[&OUTER, &HOLE]), 2.0).expect("path");
        assert_points(&bold, &[outer, hole].concat());
        let other_way = polygons(&[&reversed(OUTER), &reversed(HOLE)]);
        let bold = embolden(&other_way, 2.0).expect("path");
        assert_points(&bold, &[reversed(outer), reversed(hole)].concat());
    }

    /// A point given twice, as at the end of a contour, is one corner.
    #[test]
    fn repeated_points_move_together() {
        let points = [OUTER[0], OUTER[1], OUTER[1], OUTER[2], OUTER[3], OUTER[0]];
        let bold = embolden(&polygons(&[&points]), 2.0).expect("path");
        let (a, b) = ((0.0, 0.0), (22.0, 0.0));
        assert_points(&bold, &[a, b, b, (22.0, -22.0), (0.0, -22.0), a]);
    }

    #[test]
    fn curves_stay_curves() {
        let mut builder = PathBuilder::new();
        builder.move_to(0.0, 0.0);
        builder.quad_to(10.0, 0.0, 10.0, -10.0);
        builder.cubic_to(10.0, -20.0, 0.0, -20.0, 0.0, -10.0);
        builder.close();
        let bold = embolden(&builder.finish().expect("path"), 2.0).expect("path");
        let kinds: Vec<_> = bold
            .segments()
            .map(|segment| match segment {
                PathSegment::MoveTo(_) => 'm',
                PathSegment::LineTo(_) => 'l',
                PathSegment::QuadTo(..) => 'q',
                PathSegment::CubicTo(..) => 'c',
                PathSegment::Close => 'z',
            })
            .collect();
        assert_eq!(kinds, ['m', 'q', 'c', 'z']);
        let expected = [
            (0.0, 0.0),
            (12.0, 0.0),
            (12.0, -11.0),
            (12.0, -22.0),
            (0.0, -22.0),
            (0.0, -11.0),
        ];
        assert_points(&bold, &expected);
    }

    /// The tip of a thin spike stays near, and lines that go back on
    /// themselves have no outside.
    #[test]
    fn sharp_corners_are_limited() {
        let spike = polygons(&[&[(0.0, 0.0), (100.0, -0.5), (0.0, -1.0)]]);
        let bold = embolden(&spike, 2.0).expect("path");
        let tip = bold.points()[1];
        assert!((101.0..=105.0).contains(&tip.x), "{tip:?}");
        let line = polygons(&[&[(0.0, 0.0), (10.0, 0.0), (0.0, 0.0)]]);
        let bold = embolden(&line, 2.0).expect("path");
        assert!(bold.points().iter().all(|point| point.x.is_finite()));
    }
}
