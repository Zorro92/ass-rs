//! Per-pixel operations that combine positioned coverage tiles.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::CoverageTile;

/// A coverage tile plus the `(x, y)` of its top-left corner.
pub type Positioned = (CoverageTile, i32, i32);

impl CoverageTile {
    /// Coverage at `(x, y)` in the tile's own coordinates, or 0 outside it.
    fn at(&self, x: i32, y: i32) -> u8 {
        match (u32::try_from(x), u32::try_from(y)) {
            (Ok(x), Ok(y)) if x < self.width && y < self.height => {
                self.data[(y * self.width + x) as usize]
            }
            _ => 0,
        }
    }
}

/// Per-pixel maximum of two positioned tiles over their combined bounds.
///
/// Used to turn a border stroke (a band around each contour) into the whole
/// bordered glyph, which is what libass draws as the border and shadow.
#[must_use]
pub fn union(a: &Positioned, b: &Positioned) -> Positioned {
    let (ta, ax, ay) = a;
    let (tb, bx, by) = b;
    let left = (*ax).min(*bx);
    let top = (*ay).min(*by);
    let right = (ax + ta.width as i32).max(bx + tb.width as i32);
    let bottom = (ay + ta.height as i32).max(by + tb.height as i32);
    let width = (right - left).unsigned_abs();
    let height = (bottom - top).unsigned_abs();
    let mut data = vec![0u8; (width * height) as usize];
    for y in 0..height as i32 {
        for x in 0..width as i32 {
            let (px, py) = (left + x, top + y);
            data[(y as u32 * width + x as u32) as usize] =
                ta.at(px - ax, py - ay).max(tb.at(px - bx, py - by));
        }
    }
    (
        CoverageTile {
            width,
            height,
            data: Arc::new(data),
        },
        left,
        top,
    )
}

/// Remove the fill's coverage from a border tile, keeping the border's position.
///
/// Mirrors libass's outline fix-up: where the border is denser than the fill,
/// half the fill's coverage is subtracted (keeping a soft seam at the glyph
/// edge); elsewhere the border is cleared.
#[must_use]
pub fn cut_fill(border: &Positioned, fill: &Positioned) -> Positioned {
    let (tb, bx, by) = border;
    let (tf, fx, fy) = fill;
    let data: Vec<u8> = (0..tb.height as i32)
        .flat_map(|y| (0..tb.width as i32).map(move |x| (x, y)))
        .map(|(x, y)| {
            let o = tb.at(x, y);
            let g = tf.at(x + bx - fx, y + by - fy);
            if o > g {
                o - g / 2
            } else {
                0
            }
        })
        .collect();
    (
        CoverageTile {
            width: tb.width,
            height: tb.height,
            data: Arc::new(data),
        },
        *bx,
        *by,
    )
}

#[cfg(test)]
mod tests {
    use super::{cut_fill, union, Arc, CoverageTile};

    fn tile(width: u32, height: u32, data: &[u8]) -> CoverageTile {
        CoverageTile {
            width,
            height,
            data: Arc::new(data.to_vec()),
        }
    }

    #[test]
    fn union_takes_maximum_over_combined_bounds() {
        let a = (tile(2, 1, &[10, 200]), 0, 0);
        let b = (tile(2, 1, &[50, 60]), 1, 0);
        let (t, x, y) = union(&a, &b);
        assert_eq!((t.width, t.height, x, y), (3, 1, 0, 0));
        assert_eq!(t.data.as_slice(), &[10, 200, 60]);
    }

    #[test]
    fn union_handles_tiles_overhanging_on_different_sides() {
        let a = (tile(2, 2, &[1, 2, 3, 4]), 4, 1);
        let b = (tile(3, 3, &[10, 11, 12, 13, 14, 15, 16, 17, 18]), 2, 2);
        let (t, x, y) = union(&a, &b);
        assert_eq!((t.width, t.height, x, y), (4, 4, 2, 1));
        assert_eq!(
            t.data.as_slice(),
            &[0, 0, 1, 2, 10, 11, 12, 4, 13, 14, 15, 0, 16, 17, 18, 0]
        );
        let (swapped, sx, sy) = union(&b, &a);
        assert_eq!((swapped.width, swapped.height, sx, sy), (4, 4, 2, 1));
        assert_eq!(swapped.data, t.data);
    }

    #[test]
    fn cut_fill_aligns_offset_tiles() {
        let border = (tile(2, 2, &[200, 200, 200, 200]), 5, 7);
        let fill = (tile(1, 1, &[255]), 6, 8);
        let (t, x, y) = cut_fill(&border, &fill);
        assert_eq!((x, y), (5, 7));
        assert_eq!(t.data.as_slice(), &[200, 200, 200, 0]);
    }

    #[test]
    fn cut_fill_clears_border_under_solid_fill() {
        let border = (tile(3, 1, &[255, 255, 255]), 0, 0);
        let fill = (tile(1, 1, &[255]), 1, 0);
        let (t, x, y) = cut_fill(&border, &fill);
        assert_eq!((x, y), (0, 0));
        assert_eq!(t.data.as_slice(), &[255, 0, 255]);
    }

    #[test]
    fn cut_fill_halves_partial_fill_at_edges() {
        let border = (tile(2, 1, &[200, 100]), 0, 0);
        let fill = (tile(2, 1, &[100, 100]), 0, 0);
        let (t, _, _) = cut_fill(&border, &fill);
        assert_eq!(t.data.as_slice(), &[150, 0]);
    }
}
