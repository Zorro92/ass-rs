//! The outline of a border around a shape, as libass draws it.
//!
//! The border of a shape is made of two outlines, one on either side of its
//! contours, and covers what lies inside any of them. Lines, curves and the
//! joints between them are followed one by one: a curve becomes a curve again
//! where that is close enough, and is halved otherwise. All lengths but the
//! places themselves are in "normal space", where the border is 1 wide.
//!
//! Ported from libass's `ass_outline.c` (`ass_outline_stroke`), which has this
//! notice:
//!
//! Copyright (C) 2016 Vabishchevich Nikolay <vabnick@gmail.com>
//!
//! Permission to use, copy, modify, and distribute this software for any
//! purpose with or without fee is hereby granted, provided that the above
//! copyright notice and this permission notice appear in all copies.
//!
//! THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
//! WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
//! ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
//! WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
//! ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
//! OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

mod arc;
mod cubic;
mod cubic_fit;
mod quadratic;
mod side;
#[cfg(test)]
mod tests;
mod vector;

use tiny_skia::{Path, PathSegment, Point};

use side::{Segment, Side, MAX_PLACE};
use vector::{Place, Vector, Way};

/// How far the outlines may be from where the border ends, which is also the
/// step that its width changes by. A pixel of the outline has 64 of these
/// units.
const PRECISION: i32 = 16;

/// A set of the two outlines.
type Sides = u8;
const FIRST: Sides = 1;
const SECOND: Sides = 2;
const BOTH: Sides = FIRST | SECOND;

/// What counts as close enough, for a border of some width.
struct Limits {
    /// Normals with a dot product above this one need no joint.
    merge_cos: f64,
    /// The arc of a joint is a single curve if the dot product of the normals
    /// at its ends is at least this one.
    split_cos: f64,
    /// A shorter way counts as none.
    min_len: f64,
    /// The errors allowed across quadratic and cubic curves, and along both.
    err_q: f64,
    err_c: f64,
    err_a: f64,
}

/// Follows contours and builds the outlines on both of their sides.
struct Stroker {
    sides: [Side; 2],
    /// The width of the border across and down.
    border: (f64, f64),
    /// What a way is multiplied by in normal space.
    scale: (f64, f64),
    /// Shorter ways are left out.
    least: i32,
    limits: Limits,
    /// Whether nothing of the contour is drawn yet.
    at_start: bool,
    /// The sides that are not drawn at the start of the contour, and here.
    first_skip: Sides,
    last_skip: Sides,
    first_normal: Vector,
    last_normal: Vector,
    first_point: Place,
    last_point: Place,
}

/// The two outlines of a border around `path` that is `steps` quarters of a
/// `unit` wide across and down. The unit is 64 of the stroker's own.
pub(crate) fn border_outlines(
    path: &Path,
    unit: (f64, f64),
    steps: (i32, i32),
) -> [Option<Path>; 2] {
    let unit = (unit.0 / 64.0, unit.1 / 64.0);
    let bounds = path.bounds();
    let is_far = |from: f32, to: f32, unit: f64| {
        f64::from(from.abs().max(to.abs())) / unit >= f64::from(MAX_PLACE)
    };
    if is_far(bounds.left(), bounds.right(), unit.0)
        || is_far(bounds.top(), bounds.bottom(), unit.1)
    {
        return [None, None];
    }
    // The points are at whole units, or parts of them for a small shape, but
    // for the rounding of their coordinates.
    let along = |place: f32, unit: f64| (f64::from(place) / unit + 1.0 / 128.0).floor() as i32;
    let at = |point: Point| Place::new(along(point.x, unit.0), along(point.y, unit.1));

    let mut stroker = Stroker::new(steps);
    let mut is_open = false;
    for segment in path.segments() {
        let was_open = is_open;
        is_open = !matches!(segment, PathSegment::MoveTo(_) | PathSegment::Close);
        if was_open && !is_open {
            stroker.close_contour(unit);
        }
        match segment {
            PathSegment::MoveTo(to) => stroker.last_point = at(to),
            PathSegment::LineTo(to) => stroker.add_line(at(to), BOTH),
            PathSegment::QuadTo(control, to) => stroker.add_quadratic(at(control), at(to), BOTH),
            PathSegment::CubicTo(a, b, to) => stroker.add_cubic([at(a), at(b)], at(to), BOTH),
            PathSegment::Close => {}
        }
    }
    if is_open {
        stroker.close_contour(unit);
    }
    stroker.sides.map(Side::finish)
}

impl Stroker {
    /// A stroker for borders of `steps` times [`PRECISION`] across and down.
    fn new(steps: (i32, i32)) -> Self {
        let width = (
            steps.0.saturating_mul(PRECISION),
            steps.1.saturating_mul(PRECISION),
        );
        let error = f64::from(PRECISION) / f64::from(width.0.max(width.1));
        let root = (2.0 * error).sqrt();
        Self {
            sides: [Side::default(), Side::default()],
            border: (width.0.into(), width.1.into()),
            scale: (
                1.0 / f64::from(width.0.max(PRECISION)),
                1.0 / f64::from(width.1.max(PRECISION)),
            ),
            least: PRECISION,
            limits: Limits {
                merge_cos: 1.0 - error,
                split_cos: 1.0 + 8.0 * error - 4.0 * (1.0 + error) * root,
                min_len: error / 4.0,
                err_q: 8.0 * (1.0 + error) * (1.0 + error),
                err_c: 390.0 * error * error,
                err_a: root,
            },
            at_start: true,
            first_skip: 0,
            last_skip: 0,
            first_normal: Vector::ZERO,
            last_normal: Vector::ZERO,
            first_point: Place::new(0, 0),
            last_point: Place::new(0, 0),
        }
    }

    /// `way` in normal space, turned by 90 degrees.
    fn normal_way(&self, way: Way) -> Vector {
        Vector {
            x: f64::from(way.y) * self.scale.1,
            y: -f64::from(way.x) * self.scale.0,
        }
    }

    /// Do something with each of the `sides` and the point `offset` away from
    /// `at` on it.
    fn on_sides(
        &mut self,
        at: Place,
        offset: Vector,
        sides: Sides,
        draw: impl Fn(&mut Side, Place),
    ) {
        let x = (self.border.0 * offset.x) as i32;
        let y = (self.border.1 * offset.y) as i32;
        let [first, second] = &mut self.sides;
        if sides & FIRST != 0 {
            draw(first, Place::new(at.x + x, at.y + y));
        }
        if sides & SECOND != 0 {
            draw(second, Place::new(at.x - x, at.y - y));
        }
    }

    /// Start a `segment` of the outlines `offset` away from `at`.
    fn begin(&mut self, at: Place, offset: Vector, segment: Segment, sides: Sides) {
        self.on_sides(at, offset, sides, |side, place| side.begin(place, segment));
    }

    /// Add a control point `offset` away from `at`.
    fn control(&mut self, at: Place, offset: Vector, sides: Sides) {
        self.on_sides(at, offset, sides, Side::control);
    }

    /// Start a `segment` along the last normal, on sides that are drawn from
    /// here on.
    fn begin_segment(&mut self, at: Place, segment: Segment, sides: Sides) {
        self.last_skip &= !sides;
        self.begin(at, self.last_normal, segment, sides);
    }

    /// Turn to `normal` at the point `at`, with a joint if it is far enough
    /// from the last one.
    fn start_segment(&mut self, at: Place, normal: Vector, sides: Sides) {
        if self.at_start {
            self.at_start = false;
            (self.first_skip, self.last_skip) = (0, 0);
            (self.first_normal, self.last_normal) = (normal, normal);
            self.first_point = at;
            return;
        }
        let last = self.last_normal;
        let cos = last.dot(normal);
        if cos > self.limits.merge_cos {
            self.last_normal = last.plus(normal).times(1.0 / (1.0 + cos));
            return;
        }
        self.last_normal = normal;
        let inside = if last.cross(normal) < 0.0 {
            FIRST
        } else {
            SECOND
        };
        if sides & inside != 0 {
            self.begin(at, last, Segment::Line, !self.last_skip & inside);
            self.begin(at, Vector::ZERO, Segment::Line, inside);
        }
        self.last_skip = inside;
        let outside = sides & !inside;
        if outside != 0 {
            self.add_arc(at, last, normal, cos, outside);
        }
    }

    /// Leave out the `inside` of a curve between `ends` that is rounder than
    /// the border is wide. The `ways` say how far its ends point past each
    /// other, and the sine of the angle between them.
    fn skip_curve(
        &mut self,
        ends: (Place, Place),
        normal: Vector,
        ways: (f64, f64, f64),
        inside: Sides,
        is_first: bool,
    ) {
        if is_first {
            self.first_skip |= inside;
        } else {
            let drawn = !self.last_skip & inside;
            self.begin(ends.0, self.last_normal, Segment::Line, drawn);
        }
        self.last_skip |= inside;
        let (from_start, from_end, sin) = ways;
        if from_start < 0.0 || from_end < 0.0 {
            self.begin(ends.0, Vector::ZERO, Segment::Line, inside);
            self.begin(ends.1, Vector::ZERO, Segment::Line, inside);
        } else {
            let offset = normal.times(from_start / sin);
            self.begin(ends.0, offset, Segment::Line, inside);
        }
    }

    /// Follow the line from the last point to `end`.
    fn add_line(&mut self, end: Place, sides: Sides) {
        let way = end.from(self.last_point);
        if way.is_shorter_than(self.least) {
            return;
        }
        let way = self.normal_way(way);
        let normal = way.times(1.0 / way.length());
        self.start_segment(self.last_point, normal, sides);
        self.begin_segment(self.last_point, Segment::Line, sides);
        self.last_normal = normal;
        self.last_point = end;
    }

    /// Go back to where the contour started. One without a length is a dot.
    fn close_contour(&mut self, unit: (f64, f64)) {
        if self.at_start {
            self.add_circle(self.last_point, FIRST);
        } else {
            self.add_line(self.first_point, BOTH);
            self.start_segment(self.first_point, self.first_normal, BOTH);
            let (at, drawn) = (self.first_point, !self.last_skip & BOTH);
            let from_start = drawn & self.first_skip;
            self.begin(at, self.first_normal, Segment::Line, from_start);
            if self.last_normal != self.first_normal {
                let to_start = drawn & !self.first_skip;
                self.on_sides(at, self.last_normal, to_start, Side::replace_first);
            }
            self.at_start = true;
        }
        for side in &mut self.sides {
            side.close(unit);
        }
    }
}
