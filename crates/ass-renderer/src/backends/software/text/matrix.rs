//! Projective maps of the plane, for the way from a glyph to the screen.

/// A map of points `(x, y, 1)`; what it makes of them is divided by the third
/// coordinate, the depth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Matrix(pub(super) [[f64; 3]; 3]);

impl Matrix {
    /// The map that moves points by `(x, y)`.
    pub(super) const fn translation((x, y): (f64, f64)) -> Self {
        Self([[1.0, 0.0, x], [0.0, 1.0, y], [0.0, 0.0, 1.0]])
    }

    /// The map that makes points `width` and `height` times as far from the
    /// origin and then moves them by `(x, y)`.
    pub(super) const fn scale((width, height): (f64, f64), (x, y): (f64, f64)) -> Self {
        Self([[width, 0.0, x], [0.0, height, y], [0.0, 0.0, 1.0]])
    }

    /// The map that moves points sideways by `x` times their height, and down
    /// by `y` times their way to the right.
    pub(super) const fn shear(x: f64, y: f64) -> Self {
        Self([[1.0, x, 0.0], [y, 1.0, 0.0], [0.0, 0.0, 1.0]])
    }

    /// The map that does this one and then `next`.
    pub(super) fn then(&self, next: &Self) -> Self {
        let Self(first) = self;
        Self(next.0.map(|row| {
            [0, 1, 2].map(|column| {
                row[0] * first[0][column] + row[1] * first[1][column] + row[2] * first[2][column]
            })
        }))
    }

    /// Where the map takes `point`, before the division, and the depth.
    pub(super) fn apply(&self, (x, y): (f64, f64)) -> [f64; 3] {
        self.0.map(|row| row[0] * x + row[1] * y + row[2])
    }

    /// Where the map takes `point`.
    pub(super) fn point(&self, point: (f64, f64)) -> (f64, f64) {
        let [x, y, depth] = self.apply(point);
        (x / depth, y / depth)
    }

    /// The bits of the map, for a cache key.
    pub(super) fn key(&self) -> [[u64; 3]; 3] {
        self.0.map(|row| row.map(f64::to_bits))
    }
}

#[cfg(test)]
mod tests {
    use super::Matrix;

    #[test]
    fn maps_follow_each_other() {
        let both = Matrix::shear(0.5, 0.0).then(&Matrix::translation((3.0, -1.0)));
        assert_eq!(both.point((2.0, 4.0)), (7.0, 3.0));
        let scaled = Matrix::scale((2.0, 0.5), (3.0, -1.0));
        assert_eq!(scaled.point((2.0, 4.0)), (7.0, 1.0));
        let other = Matrix::translation((3.0, -1.0)).then(&Matrix::shear(0.0, 2.0));
        assert_eq!(other.point((2.0, 4.0)), (5.0, 13.0));
    }

    #[test]
    fn what_is_twice_as_deep_is_half_as_far() {
        let deep = Matrix([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.1, 1.0]]);
        assert_eq!(deep.apply((6.0, 10.0)), [6.0, 10.0, 2.0]);
        assert_eq!(deep.point((6.0, 10.0)), (3.0, 5.0));
    }
}
