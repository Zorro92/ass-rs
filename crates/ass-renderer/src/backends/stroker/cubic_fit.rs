//! How a single cubic curve follows the border along another one.

use super::vector::{Normal, Vector};
use super::{Limits, Sides, FIRST, SECOND};

/// What the outline on the inside of a curve must be like for a single curve
/// to do. A bit says that something is the case; the same bit moved left by
/// [`CHECKED`] says that it has to be as the first one tells.
pub(super) type Conditions = u32;

/// The ends of the offset curve point past each other.
pub(super) const INTERSECTION: Conditions = 1;
/// The start or the end of the offset curve runs backwards.
pub(super) const BACKWARDS: [Conditions; 2] = [2, 4];
/// The start or the end of the offset curve lies beyond the other end.
pub(super) const BEYOND: [Conditions; 2] = [8, 16];
/// The inside is the second outline.
pub(super) const INSIDE_IS_SECOND: Conditions = 32;

/// How far to the left the bits are that say which conditions count.
pub(super) const CHECKED: u32 = 6;

/// The angles between a curve's ends and the way between its control points.
pub(super) struct Bend {
    /// The dot and the cross product of the normals.
    pub(super) cos: f64,
    pub(super) sin: f64,
    /// The dot and the cross product of each normal with the turned way
    /// between the control points.
    pub(super) along: [f64; 2],
    pub(super) across: [f64; 2],
}

impl Bend {
    pub(super) fn new([first, last]: [Vector; 2], middle: Vector) -> Self {
        Self {
            cos: first.dot(last),
            sin: first.cross(last),
            along: [first.dot(middle), last.dot(middle)],
            across: [first.cross(middle), last.cross(middle)],
        }
    }

    /// The offsets of both control points and those of the `sides` that the
    /// curve they make is close enough to, or `None` without any.
    pub(super) fn offsets(
        &self,
        limits: &Limits,
        normals: [Normal; 2],
        conditions: Conditions,
        mut sides: Sides,
    ) -> Option<([Vector; 2], Sides)> {
        let slope = (self.across[0] + self.across[1]) / (self.along[0] + self.along[1]);
        let ratio = self.radial_fit(slope, limits)?;
        let r = ratio * (1.0 + self.cos) - 1.0;
        let turns = [slope * r - ratio * self.sin, slope * r + ratio * self.sin];

        let inside = if conditions & INSIDE_IS_SECOND == 0 {
            FIRST
        } else {
            SECOND
        };
        if sides & inside != 0 {
            let found = self.conditions(conditions & INSIDE_IS_SECOND != 0, r, turns, normals);
            if (found ^ conditions) & (conditions >> CHECKED) != 0 {
                sides &= !inside;
                if sides == 0 {
                    return None;
                }
            }
        }
        if !self.is_parallel(limits, turns, normals) {
            return None;
        }
        let [first, last] = normals.map(|normal| normal.unit);
        let offset = |normal: Vector, turn: f64| Vector {
            x: normal.x + normal.y * turn,
            y: normal.y - normal.x * turn,
        };
        Some(([offset(first, turns[0]), offset(last, turns[1])], sides))
    }

    /// The factor that keeps the curve as far as possible from the original
    /// all along, or `None` when that is not far enough.
    fn radial_fit(&self, t: f64, limits: &Limits) -> Option<f64> {
        const W: f64 = 0.4;
        let (c, s) = (self.cos, self.sin);
        let (c1, ss) = (1.0 + c, s * s);
        let (ts, tt) = (t * s, t * t);
        let ttc = tt * c1;
        let ttcc = ttc * c1;
        let f0 = [
            10.0 * W * (c - 1.0) + 9.0 * W * tt * c,
            2.0 * (c - 1.0) + 3.0 * tt + 2.0 * ts,
            2.0 * (c - 1.0) + 3.0 * tt - 2.0 * ts,
        ];
        let f1 = [
            18.0 * W * (ss - ttc * c),
            2.0 * ss - 6.0 * ttc - 2.0 * ts * (c + 4.0),
            2.0 * ss - 6.0 * ttc + 2.0 * ts * (c + 4.0),
        ];
        let f2 = [
            9.0 * W * (ttcc - ss) * c,
            3.0 * ss + 3.0 * ttcc + 6.0 * ts * c1,
            3.0 * ss + 3.0 * ttcc - 6.0 * ts * c1,
        ];
        let half_cos = (c1 / 2.0).sqrt();
        let inverse = 1.5 * half_cos * (half_cos + 1.0);
        let (mut aa, mut ab) = (0.0, 0.0);
        for i in 0..3 {
            let a = 2.0 * f2[i] + f1[i] * inverse;
            let b = f2[i] - f0[i] * inverse * inverse;
            aa += a * a;
            ab += a * b;
        }
        let ratio = ab / (aa * inverse + 1e-9);
        let error: f64 = (0..3)
            .map(|i| f0[i] + ratio * (f1[i] + ratio * f2[i]))
            .fold(0.0, |sum, error| sum + error * error);
        (error < limits.err_c).then_some(ratio)
    }

    fn conditions(
        &self,
        is_second: bool,
        r: f64,
        turns: [f64; 2],
        normals: [Normal; 2],
    ) -> Conditions {
        let sign = if is_second { -1.0 } else { 1.0 };
        let sin = sign * self.sin;
        let turns = turns.map(|turn| sign * turn);
        let lengths = normals.map(|normal| normal.length);
        let bit = |is_set: bool, bit: Conditions| if is_set { bit } else { 0 };
        bit(2.0 * sin * r < self.along[0] + self.along[1], INTERSECTION)
            | bit(lengths[0] - turns[0] < 0.0, BACKWARDS[0])
            | bit(lengths[1] + turns[1] < 0.0, BACKWARDS[1])
            | bit(
                lengths[0] + self.along[0] + sin - turns[1] * self.cos < 0.0,
                BEYOND[0],
            )
            | bit(
                lengths[1] + self.along[1] + sin + turns[0] * self.cos < 0.0,
                BEYOND[1],
            )
    }

    /// Whether the curve runs in the direction of the original all along.
    fn is_parallel(&self, limits: &Limits, [t0, t1]: [f64; 2], normals: [Normal; 2]) -> bool {
        let is_small = |cross: [f64; 2], dot: [f64; 2]| {
            cross[0].abs() < limits.err_a * dot[0] && cross[1].abs() < limits.err_a * dot[1]
        };
        let [l0, l1] = normals.map(|normal| normal.length);
        let (d0c, d0s) = (2.0 * self.along[0], 2.0 * self.across[0]);
        let (d1c, d1s) = (2.0 * self.along[1], 2.0 * self.across[1]);
        let at_ends = is_small(
            [d0s + 3.0 * t0 * l0, d1s + 3.0 * t1 * l1],
            [d0c + 3.0 * l0, d1c + 3.0 * l1],
        );
        if !at_ends {
            return false;
        }
        let (cl0, sl0) = (self.cos * l0, self.sin * l0);
        let (cl1, sl1) = (self.cos * l1, -self.sin * l1);
        is_small(
            [
                d0s + t0 * d0c - sl0 + t1 * cl0 - sl1 / 3.0,
                d1s + t1 * d1c - sl1 + t0 * cl1 - sl0 / 3.0,
            ],
            [
                d0c - t0 * d0s + cl0 + t1 * sl0 + cl1 / 3.0,
                d1c - t1 * d1s + cl1 + t0 * sl1 + cl0 / 3.0,
            ],
        )
    }
}
