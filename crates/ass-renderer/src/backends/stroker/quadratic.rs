//! The border along quadratic curves.

use super::vector::{Normal, Place, Vector};
use super::{Segment, Sides, Stroker, FIRST, SECOND};

/// A part of a curve.
struct Part {
    points: [Place; 3],
    /// The ways between the points in normal space, turned by 90 degrees.
    ways: [Vector; 2],
    /// Their directions and lengths.
    normals: [Normal; 2],
    /// Whether the contour starts here.
    is_first: bool,
}

impl Stroker {
    /// Follow the curve from the last point to `end`, bent towards `control`.
    pub(super) fn add_quadratic(&mut self, control: Place, end: Place, sides: Sides) {
        let start = self.last_point;
        let ways = [control.from(start), end.from(control)];
        if ways.iter().any(|way| way.is_shorter_than(self.least)) {
            self.add_line(end, sides);
            return;
        }
        self.last_point = end;
        let ways = ways.map(|way| self.normal_way(way));
        let part = Part {
            points: [start, control, end],
            ways,
            normals: ways.map(Normal::of),
            is_first: self.at_start,
        };
        self.start_segment(start, part.normals[0].unit, sides);
        self.add_quadratic_part(&part, sides);
    }

    fn add_quadratic_part(&mut self, part: &Part, mut sides: Sides) {
        let [first, last] = part.normals;
        let cos = first.unit.dot(last.unit);
        let sin = first.unit.cross(last.unit);
        let mut to_check = sides;
        let inside = if sin < 0.0 { FIRST } else { SECOND };
        if sides & inside != 0 {
            let abs_sin = sin.abs();
            let f0 = first.length * cos + last.length;
            let f1 = last.length * cos + first.length;
            let g0 = first.length * abs_sin;
            let g1 = last.length * abs_sin;
            if f0 < abs_sin && f1 < abs_sin {
                let d2 = (f0 * last.length + f1 * first.length) / 2.0;
                if d2 < g0 && d2 < g1 {
                    let [start, _, end] = part.points;
                    self.skip_curve(
                        (start, end),
                        first.unit,
                        (f0, f1, abs_sin),
                        inside,
                        part.is_first,
                    );
                    sides &= !inside;
                    if sides == 0 {
                        self.last_normal = last.unit;
                        return;
                    }
                }
                to_check ^= inside;
            } else if cos + g0 < 1.0 && cos + g1 < 1.0 {
                to_check ^= inside;
            }
        }
        if to_check != 0 {
            if let Some(middle) = self.quadratic_offset(cos, sin, [first, last]) {
                self.begin_segment(part.points[0], Segment::Quadratic, to_check);
                self.control(part.points[1], middle, to_check);
                sides &= !to_check;
                if sides == 0 {
                    self.last_normal = last.unit;
                    return;
                }
            }
        }
        self.split_quadratic(part, sides);
    }

    /// The offset of the control point for a curve along `normals`, unless a
    /// single curve is too far from where the border ends.
    fn quadratic_offset(&self, cos: f64, sin: f64, normals: [Normal; 2]) -> Option<Vector> {
        let limits = &self.limits;
        let is_round = (3.0 + cos) * (3.0 + cos) < limits.err_q * (1.0 + cos);
        if !is_round {
            return None;
        }
        let factor = 1.0 / (1.0 + cos);
        let [first, last] = normals.map(|normal| normal.length);
        let (l0, l1) = (2.0 * first, 2.0 * last);
        let (dot0, cross0) = (l0 + last * cos, (l0 * factor - last) * sin);
        let (dot1, cross1) = (l1 + first * cos, (l1 * factor - first) * sin);
        let is_straight = cross0.abs() < limits.err_a * dot0 && cross1.abs() < limits.err_a * dot1;
        is_straight.then(|| normals[0].unit.plus(normals[1].unit).times(factor))
    }

    fn split_quadratic(&mut self, part: &Part, sides: Sides) {
        let [start, control, end] = part.points;
        let halves = |a: i32, b: i32, c: i32| {
            let (left, right) = (a + b, b + c);
            [left >> 1, (left + right + 2) >> 2, right >> 1]
        };
        let xs = halves(start.x, control.x, end.x);
        let ys = halves(start.y, control.y, end.y);
        let [left, middle, right] = [0, 1, 2].map(|i| Place::new(xs[i], ys[i]));

        let [first_way, last_way] = part.ways.map(|way| way.times(0.5));
        let middle_way = first_way.plus(last_way).times(0.5);
        let length = middle_way.length();
        let [first, last] = part.normals;
        if length < self.limits.min_len {
            self.begin_segment(start, Segment::Line, sides);
            self.start_segment(middle, last.unit, sides);
            self.last_skip &= !sides;
            self.begin(middle, last.unit, Segment::Line, sides);
            return;
        }
        let normal = Normal::with_length(middle_way, length);
        for half in [
            Part {
                points: [start, left, middle],
                ways: [first_way, middle_way],
                normals: [first.halved(), normal],
                is_first: part.is_first,
            },
            Part {
                points: [middle, right, end],
                ways: [middle_way, last_way],
                normals: [normal, last.halved()],
                is_first: false,
            },
        ] {
            self.add_quadratic_part(&half, sides);
        }
    }
}
