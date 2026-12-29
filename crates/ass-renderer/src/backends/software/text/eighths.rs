//! The grid of eighths of a pixel that libass puts glyphs on
//! (`quantize_transform`).

use tiny_skia::Point;

use crate::pipeline::shaping::PlacedOutline;

/// The glyph that the others keep whole eighths of a pixel from.
#[derive(Clone, Copy, Default)]
pub(super) struct FirstGlyph {
    pub(super) pen: Point,
    pub(super) middle: Point,
    /// Eighths of a pixel on the screen, of which only the last three bits
    /// are kept.
    pub(super) eighths: (i32, i32),
}

impl FirstGlyph {
    /// This glyph, which has no place on the screen yet.
    pub(super) fn new(glyph: &PlacedOutline) -> Self {
        Self {
            pen: glyph.pen,
            middle: glyph.middle(),
            eighths: (0, 0),
        }
    }
}

/// The whole eighths of a pixel next to a place on the screen that is
/// `from_anchor` away from `anchor`, whose own place counts in 64ths.
pub(super) fn nearest_eighth(anchor: f32, from_anchor: f32) -> i32 {
    let anchor = (f64::from(anchor) * 64.0).round_ties_even() / 64.0;
    ((anchor + f64::from(from_anchor)) * 8.0).round_ties_even() as i32
}

/// The pixel and the part of a pixel to put the anchor at for a point that is
/// `from_anchor` away from it to be at `eighths`.
pub(super) fn split_pixel(eighths: i32, from_anchor: f32) -> (i32, f32) {
    let whole = from_anchor.floor();
    let part = (eighths & 7) as f32 / 8.0 - (from_anchor - whole);
    ((eighths >> 3).saturating_sub(whole as i32), part)
}

/// The way to the nearest eighth of a pixel for a point that is `from_first`
/// away from the first glyph's middle, which is at `first` eighths.
pub(super) fn way_to_eighth(from_first: f32, first: i32) -> f32 {
    let first = first as f32;
    ((from_first * 8.0 + first).round_ties_even() - first) / 8.0 - from_first
}

#[cfg(test)]
mod tests {
    use super::{nearest_eighth, split_pixel, way_to_eighth};

    #[test]
    fn halves_go_to_the_even_eighth() {
        assert_eq!(nearest_eighth(10.0, 0.0625), 80);
        assert_eq!(nearest_eighth(10.0, 0.1875), 82);
        assert_eq!(nearest_eighth(-10.0, -0.0625), -80);
    }

    #[test]
    fn the_anchor_counts_in_64ths() {
        assert_eq!(nearest_eighth(0.057, 0.0), 0);
        assert_eq!(nearest_eighth(0.054, 0.01), 0);
        assert_eq!(nearest_eighth(0.055, 0.001), 1);
    }

    #[test]
    fn the_point_and_not_the_anchor_is_on_the_grid() {
        for (eighths, from_anchor) in [(83, 4.3), (-3, 4.3), (5, -7.9), (0, 0.0)] {
            let (pixel, part) = split_pixel(eighths, from_anchor);
            let point = pixel as f32 + part + from_anchor;
            assert!((point * 8.0 - eighths as f32).abs() < 1e-4);
            assert!(part.abs() < 1.0);
        }
    }

    #[test]
    fn places_far_outside_stay_in_range() {
        assert_eq!(split_pixel(i32::MIN, f32::MAX).0, i32::MIN);
        assert_eq!(nearest_eighth(f32::MAX, 1.0), i32::MAX);
    }

    #[test]
    fn others_go_to_the_grid_of_the_first() {
        assert_eq!(way_to_eighth(1.0, 3), 0.0);
        assert!((way_to_eighth(1.1, 3) - 0.025).abs() < 1e-6);
        assert_eq!(way_to_eighth(0.0625, 0), -0.0625);
        assert_eq!(way_to_eighth(0.0625, 1), 0.0625);
    }
}
