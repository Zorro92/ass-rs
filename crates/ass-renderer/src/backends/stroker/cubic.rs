//! The border along cubic curves.

use super::cubic_fit::{
    Bend, Conditions, BACKWARDS, BEYOND, CHECKED, INSIDE_IS_SECOND, INTERSECTION,
};
use super::vector::{Normal, Place, Vector};
use super::{Segment, Sides, Stroker, FIRST, SECOND};

/// A part of a curve.
struct Part {
    points: [Place; 4],
    /// The ways between the points in normal space, turned by 90 degrees.
    ways: [Vector; 3],
    /// The directions of the first and the last way, and their lengths.
    normals: [Normal; 2],
    /// Whether the contour starts here.
    is_first: bool,
}

/// What the inside of a curve allows.
enum Inside {
    /// Nothing is drawn along it.
    Skipped,
    /// It takes several curves.
    Split,
    /// It takes one curve, if that meets these conditions.
    Follow(Conditions),
}

impl Stroker {
    /// Follow the curve from the last point to `end` with two control points.
    pub(super) fn add_cubic(&mut self, controls: [Place; 2], end: Place, sides: Sides) {
        let start = self.last_point;
        let points = [start, controls[0], controls[1], end];
        let is_short =
            |from: usize, to: usize| points[to].from(points[from]).is_shorter_than(self.least);
        let after = usize::from(!is_short(0, 1));
        let before = if is_short(2, 3) { 3 } else { 2 };
        let is_flat = after == 0 && is_short(0, 2) || before == 3 && is_short(1, 3);
        if is_flat || (after, before) == (0, 3) {
            self.add_line(end, sides);
            return;
        }
        self.last_point = end;
        let ways = [[0, 2 - after], [after, before], [4 - before, 3]]
            .map(|[from, to]| self.normal_way(points[to].from(points[from])));
        let part = Part {
            points,
            ways,
            normals: [ways[0], ways[2]].map(Normal::of),
            is_first: self.at_start,
        };
        self.start_segment(start, part.normals[0].unit, sides);
        self.add_cubic_part(&part, sides);
    }

    fn add_cubic_part(&mut self, part: &Part, mut sides: Sides) {
        let [first, last] = part.normals;
        let bend = Bend::new([first.unit, last.unit], part.ways[1]);
        let (inside, mut conditions) = if bend.sin < 0.0 {
            (FIRST, 0)
        } else {
            (SECOND, INTERSECTION | INSIDE_IS_SECOND)
        };
        let mut to_check = sides;
        let is_forward = bend.along[0] + bend.along[1] > 0.0;
        if !is_forward {
            to_check = 0;
        } else if sides & inside != 0 {
            match self.follow_inside(part, &bend, inside, conditions) {
                Inside::Skipped => {
                    sides &= !inside;
                    if sides == 0 {
                        self.last_normal = last.unit;
                        return;
                    }
                    to_check ^= inside;
                }
                Inside::Split => to_check ^= inside,
                Inside::Follow(found) => conditions = found,
            }
        }
        if to_check != 0 {
            let offsets = bend.offsets(&self.limits, part.normals, conditions, to_check);
            if let Some((offsets, checked)) = offsets {
                self.begin_segment(part.points[0], Segment::Cubic, checked);
                self.control(part.points[1], offsets[0], checked);
                self.control(part.points[2], offsets[1], checked);
                sides &= !checked;
                if sides == 0 {
                    self.last_normal = last.unit;
                    return;
                }
            }
        }
        self.split_cubic(part, sides);
    }

    /// See what the `inside` of a part allows, and draw what is left of it if
    /// the border is wider there than the curve is round.
    fn follow_inside(
        &mut self,
        part: &Part,
        bend: &Bend,
        inside: Sides,
        mut conditions: Conditions,
    ) -> Inside {
        let [first, last] = part.normals;
        let (cos, along) = (bend.cos, bend.along);
        let f0 = first.length * cos + last.length + along[1];
        let f1 = last.length * cos + first.length + along[0];
        let g0 = first.length * bend.sin - bend.across[1];
        let g1 = last.length * bend.sin + bend.across[0];
        let (abs_sin, g0, g1) = if bend.sin < 0.0 {
            (-bend.sin, -g0, -g1)
        } else {
            (bend.sin, g0, g1)
        };
        if f0 < abs_sin && f1 < abs_sin {
            let d2 = (f0 + along[1]) * last.length + (f1 + along[0]) * first.length;
            let d2 = (d2 + part.ways[1].dot(part.ways[1])) / 2.0;
            if d2 < g0 && d2 < g1 {
                let q = (d2 / (2.0 - d2)).sqrt();
                let h0 = (f0 * q + g0) * last.length;
                let h1 = (f1 * q + g1) * first.length;
                let q = q * (4.0 / 3.0 * d2);
                if h0 > q && h1 > q {
                    let ends = (part.points[0], part.points[3]);
                    let ways = (f0, f1, abs_sin);
                    self.skip_curve(ends, first.unit, ways, inside, part.is_first);
                    return Inside::Skipped;
                }
            }
            return Inside::Split;
        }

        if bend.across[0] < 0.0 {
            conditions ^= INTERSECTION << CHECKED;
        }
        if bend.across[1] < 0.0 {
            conditions ^= INTERSECTION << CHECKED | INTERSECTION;
        }
        let is_s_shaped = conditions & INTERSECTION << CHECKED != 0;
        let mut badness = if is_s_shaped { 0 } else { 1 };
        for (end, is_tight, f, crossing) in [
            (
                0,
                cos + g0 < 1.0,
                f0,
                INTERSECTION << CHECKED | INTERSECTION,
            ),
            (1, cos + g1 < 1.0, f1, INTERSECTION << CHECKED),
        ] {
            let (backwards, beyond) = (BACKWARDS[end], BEYOND[end]);
            if is_tight {
                if is_s_shaped {
                    conditions ^= backwards << CHECKED | backwards;
                    if cos < 0.0 {
                        conditions ^= beyond << CHECKED;
                    }
                    if f > abs_sin {
                        conditions ^= backwards | beyond;
                    }
                }
                badness += 1;
            } else {
                conditions ^= crossing;
                if !is_s_shaped {
                    conditions ^= backwards << CHECKED;
                    if cos > 0.0 {
                        conditions ^= beyond << CHECKED;
                    }
                }
            }
        }
        if badness > 2 {
            Inside::Split
        } else {
            Inside::Follow(conditions)
        }
    }

    fn split_cubic(&mut self, part: &Part, sides: Sides) {
        let [start, a, b, end] = part.points;
        let halves = |p0: i32, p1: i32, p2: i32, p3: i32| {
            let (left, middle, right) = (p0 + p1, p1 + p2 + 2, p2 + p3);
            let (before, after) = (left + middle, middle + right);
            [
                left >> 1,
                before >> 2,
                (before + after - 1) >> 3,
                after >> 2,
                right >> 1,
            ]
        };
        let xs = halves(start.x, a.x, b.x, end.x);
        let ys = halves(start.y, a.y, b.y, end.y);
        let [p1, p2, p3, p4, p5] = [0, 1, 2, 3, 4].map(|i| Place::new(xs[i], ys[i]));

        let [d0, middle, d4] = part.ways.map(|way| way.times(0.5));
        let d1 = d0.plus(middle).times(0.5);
        let d3 = middle.plus(d4).times(0.5);
        let d2 = d1.plus(d3).times(0.5);
        let length = d2.length();
        let [first, last] = part.normals.map(Normal::halved);
        let mut halves = [
            Part {
                points: [start, p1, p2, p3],
                ways: [d0, d1, d2],
                normals: [first, first],
                is_first: part.is_first,
            },
            Part {
                points: [p3, p4, p5, end],
                ways: [d2, d3, d4],
                normals: [last, last],
                is_first: false,
            },
        ];
        if length >= self.limits.min_len {
            let normal = Normal::with_length(d2, length);
            halves[0].normals[1] = normal;
            halves[1].normals[0] = normal;
            for half in &halves {
                self.add_cubic_part(half, sides);
            }
            return;
        }

        // The curve has a cusp, or nearly so.
        let (d1, d3) = (d1.plus(d2), d3.plus(d2));
        halves[0].ways = [d0, d1, Vector::ZERO];
        halves[1].ways = [Vector::ZERO, d3, d4];
        let corner = |way: Vector, end: Normal| {
            let length = way.length();
            if length < self.limits.min_len {
                (end, true)
            } else {
                (Normal::with_length(way, length), false)
            }
        };
        let (into, is_line_into) = corner(d1, part.normals[0]);
        let (out, is_line_out) = corner(d3, part.normals[1]);
        halves[0].normals[1] = into;
        halves[1].normals[0] = out;
        if is_line_into {
            self.begin_segment(start, Segment::Line, sides);
        } else {
            self.add_cubic_part(&halves[0], sides);
        }
        self.start_segment(p2, out.unit, sides);
        if is_line_out {
            self.begin_segment(p3, Segment::Line, sides);
        } else {
            self.add_cubic_part(&halves[1], sides);
        }
    }
}
