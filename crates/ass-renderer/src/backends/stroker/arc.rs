//! Round joints and dots.

use super::vector::{Place, Vector};
use super::{Segment, Sides, Stroker, SECOND};

/// How often an arc is halved at most.
const MAX_HALVINGS: usize = 15;

/// What the sum of the normals at both ends of an arc is multiplied by to get
/// the one in its middle: for the whole arc, its halves and so on. The last
/// one gives the control point of a curve instead.
struct Factors {
    values: [f64; MAX_HALVINGS + 1],
    count: usize,
}

impl Factors {
    /// The factors for an arc whose ends have the angle with the cosine `cos`
    /// between them, down to arcs whose cosine is `split_cos` at least.
    fn new(mut cos: f64, split_cos: f64) -> Self {
        let mut values = [0.0; MAX_HALVINGS + 1];
        let mut count = 0;
        while cos < split_cos && count < MAX_HALVINGS {
            values[count] = 0.5_f64.sqrt() / (1.0 + cos).sqrt();
            cos = (1.0 + cos) * values[count];
            count += 1;
        }
        values[count] = 1.0 / (1.0 + cos);
        Self {
            values,
            count: count + 1,
        }
    }

    fn all(&self) -> &[f64] {
        &self.values[..self.count]
    }
}

impl Stroker {
    /// Draw an arc around `centre` from one normal to another, which have the
    /// dot product `cos`.
    pub(super) fn add_arc(
        &mut self,
        centre: Place,
        from: Vector,
        to: Vector,
        cos: f64,
        sides: Sides,
    ) {
        if cos >= 0.0 {
            let factors = Factors::new(cos, self.limits.split_cos);
            self.add_arc_parts(centre, from, to, factors.all(), sides);
            return;
        }
        let half = 0.5_f64.sqrt();
        let factor = if sides & SECOND == 0 { half } else { -half } / (1.0 - cos).sqrt();
        let middle = Vector {
            x: (to.y - from.y) * factor,
            y: (from.x - to.x) * factor,
        };
        let half_cos = (0.5 + 0.5 * cos).max(0.0).sqrt();
        let factors = Factors::new(half_cos, self.limits.split_cos);
        self.add_arc_parts(centre, from, middle, factors.all(), sides);
        self.add_arc_parts(centre, middle, to, factors.all(), sides);
    }

    fn add_arc_parts(
        &mut self,
        centre: Place,
        from: Vector,
        to: Vector,
        factors: &[f64],
        sides: Sides,
    ) {
        let Some((&factor, parts)) = factors.split_first() else {
            return;
        };
        let middle = from.plus(to).times(factor);
        if parts.is_empty() {
            self.begin(centre, from, Segment::Quadratic, sides);
            self.control(centre, middle, sides);
        } else {
            self.add_arc_parts(centre, from, middle, parts, sides);
            self.add_arc_parts(centre, middle, to, parts, sides);
        }
    }

    /// Draw a circle around `centre`.
    pub(super) fn add_circle(&mut self, centre: Place, sides: Sides) {
        let factors = Factors::new(0.0, self.limits.split_cos);
        let normals = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
        let normals = normals.map(|(x, y)| Vector { x, y });
        for (index, &from) in normals.iter().enumerate() {
            let to = normals[(index + 1) % normals.len()];
            self.add_arc_parts(centre, from, to, factors.all(), sides);
        }
    }
}
