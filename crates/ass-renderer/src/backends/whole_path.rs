//! Outlines with their points at whole units, as libass has them.
//!
//! The points of borders can be so far apart that `f32`, which the points of a
//! [`Path`] are kept in, does not hold every whole number between them.

use tiny_skia::{Path, PathBuilder, PathSegment, Point};

/// The largest coordinate that an outline may have, as in libass.
pub(crate) const MAX_PLACE: i32 = (1 << 28) - 1;

/// How far across and down a point is.
pub(crate) type Place = (i32, i32);

/// A part of a contour, from the point before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    MoveTo(Place),
    LineTo(Place),
    QuadTo(Place, Place),
    CubicTo(Place, Place, Place),
    Close,
}

/// The kind of a [`Part`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verb {
    Move,
    Line,
    Quad,
    Cubic,
    Close,
}

/// An outline of contours that are lines and curves between whole units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WholePath {
    verbs: Vec<Verb>,
    points: Vec<Place>,
    /// The smallest and the largest place across and down.
    ends: [Place; 2],
}

impl Default for WholePath {
    fn default() -> Self {
        Self {
            verbs: Vec::new(),
            points: Vec::new(),
            ends: [(i32::MAX, i32::MAX), (i32::MIN, i32::MIN)],
        }
    }
}

impl WholePath {
    /// The outline `path` with every point at the closest whole unit, of which
    /// there are `units` in one of the path.
    pub(crate) fn of(path: &Path, units: f32) -> Self {
        let whole = |length: f32| {
            let furthest = MAX_PLACE as f32;
            (length * units).round().clamp(-furthest, furthest) as i32
        };
        let place = |point: Point| (whole(point.x), whole(point.y));
        let mut outline = Self {
            points: Vec::with_capacity(path.points().len()),
            verbs: Vec::with_capacity(path.verbs().len()),
            ..Self::default()
        };
        for segment in path.segments() {
            match segment {
                PathSegment::MoveTo(to) => outline.move_to(place(to)),
                PathSegment::LineTo(to) => outline.line_to(place(to)),
                PathSegment::QuadTo(a, to) => outline.quad_to(place(a), place(to)),
                PathSegment::CubicTo(a, b, to) => outline.cubic_to(place(a), place(b), place(to)),
                PathSegment::Close => outline.close(),
            }
        }
        outline
    }

    /// Make room for a closed contour, including its move and closing line.
    pub(crate) fn reserve_contour(&mut self, segments: usize, points: usize) {
        self.verbs.reserve(segments + 2);
        self.points.reserve(points + 1);
    }

    pub(crate) fn move_to(&mut self, to: Place) {
        self.add(Verb::Move, &[to]);
    }

    pub(crate) fn line_to(&mut self, to: Place) {
        self.add(Verb::Line, &[to]);
    }

    pub(crate) fn quad_to(&mut self, control: Place, to: Place) {
        self.add(Verb::Quad, &[control, to]);
    }

    pub(crate) fn cubic_to(&mut self, first: Place, second: Place, to: Place) {
        self.add(Verb::Cubic, &[first, second, to]);
    }

    /// End the contour with a line to its start.
    pub(crate) fn close(&mut self) {
        self.add(Verb::Close, &[]);
    }

    fn add(&mut self, verb: Verb, points: &[Place]) {
        self.verbs.push(verb);
        points.iter().for_each(|point| self.add_point(*point));
    }

    fn add_point(&mut self, (x, y): Place) {
        let [least, most] = &mut self.ends;
        *least = (least.0.min(x), least.1.min(y));
        *most = (most.0.max(x), most.1.max(y));
        self.points.push((x, y));
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The memory that the points and their verbs take, in bytes.
    pub(crate) fn size(&self) -> usize {
        self.points.capacity() * size_of::<Place>() + self.verbs.capacity() * size_of::<Verb>()
    }

    /// All points, also the ones that curves only bend towards.
    pub(crate) fn points(&self) -> &[Place] {
        &self.points
    }

    /// The left, top, right and bottom edge of the box around the points, or
    /// `None` without any.
    pub(crate) fn bounds(&self) -> Option<[i32; 4]> {
        let [(left, top), (right, bottom)] = self.ends;
        (!self.is_empty()).then_some([left, top, right, bottom])
    }

    /// How many [`parts`](Self::parts) the outline has.
    pub(crate) fn part_count(&self) -> usize {
        self.verbs.len()
    }

    pub(crate) fn parts(&self) -> impl Iterator<Item = Part> + '_ {
        let mut points = self.points.iter().copied();
        self.verbs.iter().map_while(move |verb| {
            let mut next = || points.next();
            Some(match verb {
                Verb::Move => Part::MoveTo(next()?),
                Verb::Line => Part::LineTo(next()?),
                Verb::Quad => Part::QuadTo(next()?, next()?),
                Verb::Cubic => Part::CubicTo(next()?, next()?, next()?),
                Verb::Close => Part::Close,
            })
        })
    }

    /// The outline as a [`Path`] in the same units, or `None` when it is empty.
    pub(crate) fn path(&self) -> Option<Path> {
        let mut path = PathBuilder::new();
        let at = |(x, y): Place| (x as f32, y as f32);
        for part in self.parts() {
            match part {
                Part::MoveTo(to) => {
                    let (x, y) = at(to);
                    path.move_to(x, y);
                }
                Part::LineTo(to) => {
                    let (x, y) = at(to);
                    path.line_to(x, y);
                }
                Part::QuadTo(a, to) => {
                    let ((ax, ay), (x, y)) = (at(a), at(to));
                    path.quad_to(ax, ay, x, y);
                }
                Part::CubicTo(a, b, to) => {
                    let ((ax, ay), (bx, by), (x, y)) = (at(a), at(b), at(to));
                    path.cubic_to(ax, ay, bx, by, x, y);
                }
                Part::Close => path.close(),
            }
        }
        path.finish()
    }
}

#[cfg(test)]
impl WholePath {
    /// The outline with each point where `place` says, or `None` when that is
    /// nowhere for one of them.
    pub(crate) fn map(&self, place: impl Fn(Place) -> Option<Place>) -> Option<Self> {
        let mut mapped = Self {
            verbs: self.verbs.clone(),
            points: Vec::with_capacity(self.points.len()),
            ..Self::default()
        };
        for point in &self.points {
            mapped.add_point(place(*point)?);
        }
        Some(mapped)
    }

    /// The closed contour of lines between `points`.
    pub(crate) fn polygon(points: &[Place]) -> Self {
        let mut outline = Self::default();
        outline.move_to(points[0]);
        points[1..].iter().for_each(|point| outline.line_to(*point));
        outline.close();
        outline
    }

    /// The box between the origin and `(width, height)`.
    pub(crate) fn rect(width: i32, height: i32) -> Self {
        Self::polygon(&[(0, 0), (width, 0), (width, height), (0, height)])
    }
}

#[cfg(test)]
mod tests {
    use super::{Part, WholePath, MAX_PLACE};

    /// A contour with each kind of part.
    fn leaf() -> WholePath {
        let mut leaf = WholePath::default();
        leaf.move_to((3, -5));
        leaf.line_to((20, 0));
        leaf.quad_to((30, 10), (20, 20));
        leaf.cubic_to((10, 25), (5, 22), (0, 16));
        leaf.close();
        leaf
    }

    #[test]
    fn an_outline_is_the_same_as_a_path() {
        let path = leaf().path().expect("path");
        assert_eq!(WholePath::of(&path, 1.0), leaf());
        let parts: Vec<Part> = leaf().parts().collect();
        assert_eq!(parts[0], Part::MoveTo((3, -5)));
        assert_eq!(parts[3], Part::CubicTo((10, 25), (5, 22), (0, 16)));
        assert_eq!((parts.len(), leaf().part_count()), (5, 5));
    }

    #[test]
    fn points_of_paths_go_to_whole_units() {
        let mut path = tiny_skia::PathBuilder::new();
        path.move_to(0.24, -7.6);
        path.line_to(1e30, 0.25);
        let outline = WholePath::of(&path.finish().expect("path"), 2.0);
        assert_eq!(outline.points(), [(0, -15), (MAX_PLACE + 1, 1)]);
    }

    #[test]
    fn the_bounds_hold_all_points() {
        assert_eq!(WholePath::default().bounds(), None);
        assert_eq!(leaf().bounds(), Some([0, -5, 30, 25]));
        let far = leaf().map(|(x, y)| Some((x + MAX_PLACE - 30, -y)));
        let bounds = far.expect("outline").bounds();
        assert_eq!(bounds, Some([MAX_PLACE - 30, -25, MAX_PLACE, 5]));
        assert_eq!(leaf().map(|(x, y)| (x != 5).then_some((x, y))), None);
    }
}
