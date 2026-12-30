//! Making the strokes of an outline heavier the way FreeType does. How it
//! moves the points was learned by comparing the glyphs of 200 fonts
//! before and after.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use super::edge::{Edge, ONE};
use super::glyph_outline::{GlyphOutline, OutlinePoint};

/// The cosine between the edges at a corner from which on it is so sharp that
/// it does not move away from them, in parts of [`ONE`].
const SHARPEST: i64 = -ONE / 16 * 15;

impl GlyphOutline {
    /// Move the edges outwards by half of `strength`, and all of the outline
    /// to the right and up by as much. So it grows by `strength` in both
    /// directions, and its left and bottom edges stay. Half of `strength` is
    /// rounded down to whole units.
    pub(super) fn embolden(&mut self, strength: i32) {
        let half = strength / 2;
        let area = self.area();
        if area == 0 {
            return;
        }
        let reach = i64::from(half) * area.signum();
        for contour in &mut self.contours {
            let shifts: Vec<_> = (0..contour.len())
                .map(|at| corner_shift(contour, at, reach))
                .collect();
            for (point, shift) in contour.iter_mut().zip(shifts) {
                if let Some((x, y)) = shift {
                    point.x += x + half;
                    point.y += y + half;
                }
            }
        }
    }

    /// Twice the area within the points, positive if they run anticlockwise.
    /// The holes of a glyph run the other way than what they are in.
    fn area(&self) -> i64 {
        let cross = |a: &OutlinePoint, b: &OutlinePoint| {
            i64::from(a.x) * i64::from(b.y) - i64::from(b.x) * i64::from(a.y)
        };
        let contour_area = |contour: &Vec<OutlinePoint>| -> i64 {
            let next = contour.iter().cycle().skip(1);
            contour.iter().zip(next).map(|(a, b)| cross(a, b)).sum()
        };
        self.contours.iter().map(contour_area).sum()
    }
}

/// How far point `at` moves when the edges of an anticlockwise `contour` move
/// outwards by `reach`, or those of a clockwise one by `-reach`. `None` when
/// all the points are at one place.
fn corner_shift(contour: &[OutlinePoint], at: usize, reach: i64) -> Option<(i32, i32)> {
    let count = contour.len();
    let corner = contour[at];
    let from = (1..count).find_map(|back| Edge::new(contour[(at + count - back) % count], corner));
    let to = (1..count).find_map(|on| Edge::new(corner, contour[(at + on) % count]));
    let (from, to) = (from?, to?);
    let part = |a, b| share(a, b, ONE);
    let cosine = part(from.x, to.x) + part(from.y, to.y);
    if cosine <= SHARPEST {
        return Some((0, 0));
    }
    let inwards = (part(from.y, to.x) - part(from.x, to.y)) * reach.signum();
    let (room, spread) = (from.length.min(to.length), ONE + cosine);
    let (length, whole) = if part(reach.abs(), inwards) <= part(room, spread) {
        (reach, spread)
    } else {
        (room * reach.signum(), inwards)
    };
    let shift = |parts| share(parts, length, whole) as i32;
    Some((shift(from.y + to.y), shift(-(from.x + to.x))))
}

/// `a / whole` of `b`, rounded to a whole number, halves away from zero.
fn share(a: i64, b: i64, whole: i64) -> i64 {
    let product = a * b;
    product.signum() * ((product.abs() + whole / 2) / whole)
}

#[cfg(test)]
mod tests {
    use super::super::glyph_outline::{GlyphOutline, Kind, OutlinePoint};

    type Polygon<'a> = &'a [(i32, i32)];

    fn polygons(polygons: &[Polygon<'_>]) -> GlyphOutline {
        let point = |&(x, y): &(i32, i32)| OutlinePoint {
            x,
            y,
            kind: Kind::On,
        };
        let contours = polygons.iter().map(|points| points.iter().map(point));
        GlyphOutline {
            contours: contours.map(Iterator::collect).collect(),
        }
    }

    fn assert_emboldened(before: &[Polygon<'_>], strength: i32, expected: &[Polygon<'_>]) {
        let mut outline = polygons(before);
        outline.embolden(strength);
        assert_eq!(outline, polygons(expected));
    }

    const OUTER: [(i32, i32); 4] = [(0, 0), (20, 0), (20, 20), (0, 20)];
    const HOLE: [(i32, i32); 4] = [(5, 5), (5, 15), (15, 15), (15, 5)];

    fn reversed<const N: usize>(mut points: [(i32, i32); N]) -> [(i32, i32); N] {
        points.reverse();
        points
    }

    #[test]
    fn edges_move_out_and_holes_shrink() {
        let outer = [(0, 0), (22, 0), (22, 22), (0, 22)];
        let hole = [(7, 7), (7, 15), (15, 15), (15, 7)];
        assert_emboldened(&[&OUTER, &HOLE], 2, &[&outer, &hole]);
        assert_emboldened(
            &[&reversed(OUTER), &reversed(HOLE)],
            2,
            &[&reversed(outer), &reversed(hole)],
        );
    }

    #[test]
    fn half_of_the_strength_is_rounded_down() {
        assert_emboldened(&[&OUTER], 3, &[&[(0, 0), (22, 0), (22, 22), (0, 22)]]);
        assert_emboldened(&[&OUTER], 1, &[&OUTER]);
    }

    /// A point given twice is one corner.
    #[test]
    fn repeated_points_move_together() {
        let points = [OUTER[0], OUTER[1], OUTER[1], OUTER[2], OUTER[3], OUTER[0]];
        let expected = [(0, 0), (22, 0), (22, 0), (22, 22), (0, 22), (0, 0)];
        assert_emboldened(&[&points], 2, &[&expected]);
    }

    #[test]
    fn a_contour_at_one_place_stays() {
        let dot = [(9, 9), (9, 9)];
        let outer = [(0, 0), (22, 0), (22, 22), (0, 22)];
        assert_emboldened(&[&OUTER, &dot], 2, &[&outer, &dot]);
    }

    #[test]
    fn an_outline_without_an_area_stays() {
        let line = [(0, 0), (100, 0), (200, 0)];
        assert_emboldened(&[&line], 20, &[&line]);
    }

    /// The tip of a thin spike only moves with the whole outline.
    #[test]
    fn sharp_corners_do_not_move_away() {
        let mut spike = polygons(&[&[(0, 0), (1000, 3), (0, 6)]]);
        spike.embolden(20);
        let expected = polygons(&[&[(0, 0), (1010, 13), (0, 26)]]);
        assert_eq!(spike, expected);
    }

    /// A notch from below, whose tip is so sharp that the lengths of its edges
    /// limit how far it goes. That limit and the one for all corners are close
    /// to each other: in whole units FreeType, whose points are expected here,
    /// finds them the same.
    #[test]
    fn limits_are_compared_in_whole_units() {
        let points = [
            (0, 0),
            (1000, 0),
            (1000, 1824),
            (1232, 1472),
            (2400, 0),
            (3000, 0),
            (3000, 3000),
            (0, 3000),
        ];
        let mut outline = polygons(&[&points]);
        outline.embolden(256);
        let tip = outline.contours[0][2];
        assert_eq!((tip.x, tip.y), (1256, 1525));
    }

    /// The edge before the middle corner is 11.3 units long, which are 11 for
    /// FreeType, whose points are expected here.
    #[test]
    fn edges_are_whole_units_long() {
        let points = [
            (0, 0),
            (1000, 0),
            (1000, 1000),
            (992, 992),
            (792, 982),
            (0, 1000),
        ];
        let mut outline = polygons(&[&points]);
        outline.embolden(256);
        let corner = outline.contours[0][3];
        assert_eq!((corner.x, corner.y), (1108, 1148));
    }

    /// The directions of the edges are not the nearest ones that fit in 65536ths
    /// for FreeType, whose points are expected here.
    #[test]
    fn directions_are_as_close_as_those_of_freetype() {
        let slope = [(0, 0), (250, 1), (130, 440)];
        assert_emboldened(&[&slope], 256, &[&[(-43, -1), (545, 2), (263, 1036)]]);
        let steep = [(0, 0), (110, 2), (160, 210)];
        assert_emboldened(&[&steep], 256, &[&[(-134, -5), (339, 4), (555, 899)]]);
    }

    /// The notch of an L whose edges are shorter than the shift: the corner
    /// moves by the length of the shorter one at most.
    #[test]
    fn inner_corners_stay_within_their_edges() {
        let steps = [(0, 0), (100, 0), (100, 50), (96, 50), (96, 100), (0, 100)];
        let mut outline = polygons(&[&steps]);
        outline.embolden(20);
        let notch = outline.contours[0][3];
        assert_eq!((notch.x, notch.y), (96 + 4 + 10, 50 + 4 + 10));
    }
}
