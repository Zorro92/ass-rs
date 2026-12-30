//! The way between two points of an outline in whole numbers, as `FreeType`
//! finds it when it makes a glyph heavier. How it rounds was learned from how
//! far it moves the corners of triangles.

use super::glyph_outline::OutlinePoint;

/// A direction has parts of this size.
pub(super) const ONE: i64 = 1 << 16;

/// The way between two points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Edge {
    /// How much of its length it goes to the right, in parts of [`ONE`].
    pub(super) x: i64,
    /// The same for up.
    pub(super) y: i64,
    /// Its length.
    pub(super) length: i64,
}

impl Edge {
    /// `None` when the points are at the same place.
    pub(super) fn new(from: OutlinePoint, to: OutlinePoint) -> Option<Self> {
        let x = i64::from(to.x) - i64::from(from.x);
        let y = i64::from(to.y) - i64::from(from.y);
        let size = Self::up_right(x.abs(), y.abs())?;
        Some(Self {
            x: x.signum() * size.x,
            y: y.signum() * size.y,
            ..size
        })
    }

    /// The way `x` to the right and `y` up, neither of which is negative.
    fn up_right(x: i64, y: i64) -> Option<Self> {
        if x == 0 || y == 0 {
            let length = x + y;
            return (length > 0).then(|| Self {
                x: x.signum() * ONE,
                y: y.signum() * ONE,
                length,
            });
        }
        let bits = bits_to_one(rough_length(x, y));
        let (near_x, near_y) = (shifted(x, bits), shifted(y, bits));
        let near = if bits < 0 {
            shifted(rough_length(x, y), bits)
        } else {
            rough_length(near_x, near_y)
        };
        let (x, y) = unit(near_x, near_y, ONE - near);
        let length = ONE + (x * near_x + y * near_y - ONE * ONE) / ONE;
        let half = shifted(1, bits - 1);
        Some(Self {
            x,
            y,
            length: shifted(length + half, -bits),
        })
    }
}

/// The length of the way `x` to the right and `y` up, up to an eighth too long.
fn rough_length(x: i64, y: i64) -> i64 {
    x.max(y) + (x.min(y) >> 1)
}

/// By how many bits to shift `length` to the left to get it between two thirds
/// and four thirds of [`ONE`].
fn bits_to_one(length: i64) -> i32 {
    let bits = length.ilog2();
    let is_short = length < (4 << bits) / 3;
    15 - bits as i32 + i32::from(is_short)
}

/// `value` shifted to the left by `bits`, or to the right if they are negative.
fn shifted(value: i64, bits: i32) -> i64 {
    if bits < 0 {
        value >> -bits
    } else {
        value << bits
    }
}

/// The way `x` to the right and `y` up made as long as [`ONE`] by Newton's
/// method. To begin with it is made longer by `more` parts of [`ONE`].
fn unit(x: i64, y: i64, mut more: i64) -> (i64, i64) {
    let longer = |more| (x + ((x * more) >> 16), y + ((y * more) >> 16));
    let correction = |more| {
        let (x, y) = longer(more);
        let missing = ONE * ONE - x * x - y * y;
        ((missing >> 9) * ((ONE + more) >> 8)) >> 16
    };
    more += correction(more);
    loop {
        match correction(more) {
            step @ 1.. => more += step,
            _ => return longer(more),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::glyph_outline::{Kind, OutlinePoint};
    use super::{Edge, ONE};

    /// The edge from a point to the one `x` to its right and `y` above it.
    fn edge(x: i32, y: i32) -> Option<(i64, i64, i64)> {
        let point = |x, y| OutlinePoint {
            x,
            y,
            kind: Kind::On,
        };
        let edge = Edge::new(point(7, -9), point(7 + x, y - 9))?;
        Some((edge.x, edge.y, edge.length))
    }

    #[test]
    fn level_and_upright_edges_are_exact() {
        assert_eq!(edge(0, 0), None);
        assert_eq!(edge(5, 0), Some((ONE, 0, 5)));
        assert_eq!(edge(0, -300_000), Some((0, -ONE, 300_000)));
    }

    /// The directions were measured with `FreeType`.
    #[test]
    fn directions_are_those_of_freetype() {
        let direction = |x, y| edge(x, y).map(|(x, y, _)| (x, y));
        assert_eq!(direction(1, 1), Some((46_341, 46_341)));
        assert_eq!(direction(3, 9), Some((20_724, 62_173)));
        assert_eq!(direction(5, -8), Some((34_734, -55_574)));
        assert_eq!(direction(-11, 16), Some((-37_128, 54_004)));
        assert_eq!(direction(75_437, 28_535), Some((61_297, 23_186)));
        assert_eq!(direction(-549_789, 204_799), Some((-61_414, 22_876)));
    }

    /// So were the lengths, which are 15 240.47, 8900.53 and 13 461.35 in fact.
    #[test]
    fn lengths_are_those_of_freetype() {
        let length = |x, y| edge(x, y).map(|(.., length)| length);
        assert_eq!(length(9711, -11_746), Some(15_241));
        assert_eq!(length(1803, -8716), Some(8900));
        assert_eq!(length(-13_188, -2699), Some(13_462));
    }

    #[test]
    fn the_longest_edges_do_no_harm() {
        let corner = |at| OutlinePoint {
            x: at,
            y: at,
            kind: Kind::On,
        };
        let edge = Edge::new(corner(i32::MIN), corner(i32::MAX));
        let length = edge.map(|edge| edge.length >> 20);
        assert_eq!(length, Some(5792));
    }
}
