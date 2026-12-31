//! Projective maps of the plane, for the way from a glyph to the screen.

/// A map of points `(x, y, 1)`; what it makes of them is divided by the third
/// coordinate, the depth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Matrix(pub(super) [[f64; 3]; 3]);

impl Matrix {
    /// The map that makes points `width` and `height` times as far from the
    /// origin and moves them by `(x, y)` before it does this one.
    pub(super) fn sized(&self, (width, height): (f64, f64), (x, y): (f64, f64)) -> Self {
        Self(self.0.map(|[across, down, start]| {
            [across * width, down * height, across * x + down * y + start]
        }))
    }

    /// Where the map takes `point`, before the division, and the depth.
    pub(super) fn apply(&self, (x, y): (f64, f64)) -> [f64; 3] {
        self.0.map(|row| row[0] * x + row[1] * y + row[2])
    }
}

#[cfg(test)]
mod tests {
    use super::Matrix;

    #[test]
    fn what_is_sized_is_moved_before_the_map() {
        let sheared = Matrix([[1.0, 0.5, 3.0], [0.0, 1.0, -1.0], [0.0, 0.0, 1.0]]);
        assert_eq!(sheared.apply((2.0, 4.0)), [7.0, 3.0, 1.0]);
        let sized = sheared.sized((2.0, 0.5), (10.0, 2.0));
        assert_eq!(sized.apply((0.0, 0.0)), [14.0, 1.0, 1.0]);
        assert_eq!(sized.apply((2.0, 4.0)), [19.0, 3.0, 1.0]);
    }
}
