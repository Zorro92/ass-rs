//! Points and ways for the stroker.

/// A point in whole units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) x: i32,
    pub(super) y: i32,
}

impl Place {
    pub(super) const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// The way here from `start`.
    pub(super) const fn from(self, start: Self) -> Way {
        Way {
            x: self.x - start.x,
            y: self.y - start.y,
        }
    }
}

/// The way from one [`Place`] to another.
#[derive(Clone, Copy)]
pub(super) struct Way {
    pub(super) x: i32,
    pub(super) y: i32,
}

impl Way {
    /// Whether the way is shorter than `least` along both axes.
    pub(super) const fn is_shorter_than(self, least: i32) -> bool {
        self.x > -least && self.x < least && self.y > -least && self.y < least
    }
}

/// A way in the space where the border is 1 wide on every side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Vector {
    pub(super) x: f64,
    pub(super) y: f64,
}

impl Vector {
    pub(super) const ZERO: Self = Self { x: 0.0, y: 0.0 };

    pub(super) fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    pub(super) fn cross(self, other: Self) -> f64 {
        self.x * other.y - self.y * other.x
    }

    pub(super) fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub(super) fn plus(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
        }
    }

    pub(super) fn times(self, factor: f64) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
        }
    }
}

/// The direction of a way, and how long it is.
#[derive(Clone, Copy)]
pub(super) struct Normal {
    pub(super) unit: Vector,
    pub(super) length: f64,
}

impl Normal {
    pub(super) fn of(way: Vector) -> Self {
        Self::with_length(way, way.length())
    }

    /// The direction of `way`, which is known to have this `length`.
    pub(super) fn with_length(way: Vector, length: f64) -> Self {
        Self {
            unit: way.times(1.0 / length),
            length,
        }
    }

    /// The same direction half as long.
    pub(super) fn halved(self) -> Self {
        Self {
            length: self.length / 2.0,
            ..self
        }
    }
}
