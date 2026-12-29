//! Where libass splits curves into lines, ported from its `ass_rasterizer.c`
//! (ISC licence): a curve is halved until its control points are at most a
//! quarter of a pixel away from the line between its ends. All points are in
//! 64ths of a pixel. The lines have to be the same as libass's, because the
//! coverage at the edge of a curve depends on them.
//!
//! Copyright (C) 2014 Vabishchevich Nikolay <vabnick@gmail.com>
//!
//! Permission to use, copy, modify, and distribute this software for any
//! purpose with or without fee is hereby granted, provided that the above
//! copyright notice and this permission notice appear in all copies.
//!
//! THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
//! WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
//! ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
//! WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
//! ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
//! OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

/// A point in 64ths of a pixel.
pub(super) type Point = (i64, i64);

/// How far a control point may lie from the line that replaces its curve.
const TOLERANCE: i64 = 16;

/// The farthest a coordinate may be from zero (libass's `OUTLINE_MAX`), which
/// keeps products of two distances within 64 bits.
const MAX: f32 = (1 << 28) as f32;

/// The point at `(x, y)` in pixels.
pub(super) fn point((x, y): (f32, f32)) -> Point {
    let units = |pixels: f32| (pixels * 64.0).round().clamp(-MAX, MAX) as i64;
    (units(x), units(y))
}

/// The place in pixels of a [`Point`].
pub(super) fn pixels((x, y): Point) -> (f32, f32) {
    (x as f32 / 64.0, y as f32 / 64.0)
}

/// Whether `control` lies too far from the line between `start` and `end`.
fn strays(start: Point, end: Point, control: Point) -> bool {
    let (rx, ry) = (end.0 - start.0, end.1 - start.1);
    let (x, y) = (control.0 - start.0, control.1 - start.1);
    let limit = TOLERANCE * rx.abs().max(ry.abs());
    let (along, across) = (rx * x + ry * y, rx * y - ry * x);
    along < -limit || along > rx * rx + ry * ry + limit || across.abs() > limit
}

/// Call `split` with the points between the start and the end of a quadratic
/// curve where one line ends and the next one starts.
pub(super) fn split_quad(curve: [Point; 3], split: &mut impl FnMut(Point)) {
    let [start, control, end] = curve;
    if !strays(start, end, control) {
        return;
    }
    let first = (start.0 + control.0, start.1 + control.1);
    let second = (control.0 + end.0, control.1 + end.1);
    let middle = ((first.0 + second.0 + 2) >> 2, (first.1 + second.1 + 2) >> 2);
    split_quad([start, (first.0 >> 1, first.1 >> 1), middle], split);
    split(middle);
    split_quad([middle, (second.0 >> 1, second.1 >> 1), end], split);
}

/// Call `split` with the points between the start and the end of a cubic
/// curve where one line ends and the next one starts.
pub(super) fn split_cubic(curve: [Point; 4], split: &mut impl FnMut(Point)) {
    let [a, b, c, d] = curve;
    if !strays(a, d, b) && !strays(a, d, c) {
        return;
    }
    let first = (a.0 + b.0, a.1 + b.1);
    let center = (b.0 + c.0 + 2, b.1 + c.1 + 2);
    let last = (c.0 + d.0, c.1 + d.1);
    let before = (first.0 + center.0, first.1 + center.1);
    let after = (center.0 + last.0, center.1 + last.1);
    let middle = ((before.0 + after.0 - 1) >> 3, (before.1 + after.1 - 1) >> 3);
    let shifted = |point: Point, by: u32| (point.0 >> by, point.1 >> by);
    split_cubic([a, shifted(first, 1), shifted(before, 2), middle], split);
    split(middle);
    split_cubic([middle, shifted(after, 2), shifted(last, 1), d], split);
}

#[cfg(test)]
mod tests {
    use super::{split_cubic, split_quad, Point};

    /// The points where libass's own `add_quadratic` splits these curves.
    #[test]
    fn quadratic_curves_are_split_like_libass() {
        let cases: [([Point; 3], &[Point]); 5] = [
            (
                [(0, 0), (320, 0), (320, 320)],
                &[(140, 20), (240, 80), (300, 180)],
            ),
            (
                [(-7, 12), (501, -333), (90, 415)],
                &[
                    (106, -57),
                    (190, -92),
                    (245, -93),
                    (271, -60),
                    (269, 7),
                    (238, 109),
                ],
            ),
            ([(0, 0), (10, 9), (40, 0)], &[]),
            ([(5, 5), (900, 900), (5, 5)], &[]),
            (
                [(0, 0), (640, 0), (321, 1)],
                &[(400, 0), (425, 0), (420, 0)],
            ),
        ];
        for (curve, expected) in cases {
            let mut points = Vec::new();
            split_quad(curve, &mut |point| points.push(point));
            assert_eq!(points, expected, "{curve:?}");
        }
    }

    /// The points where libass's own `add_cubic` splits these curves.
    #[test]
    fn cubic_curves_are_split_like_libass() {
        let cases: [([Point; 4], &[Point]); 4] = [
            (
                [(0, 0), (0, 177), (143, 320), (320, 320)],
                &[(25, 125), (94, 226), (195, 295)],
            ),
            (
                [(13, -20), (700, 300), (-400, 310), (250, -35)],
                &[
                    (193, 85),
                    (248, 161),
                    (218, 207),
                    (145, 222),
                    (70, 205),
                    (35, 158),
                    (81, 78),
                ],
            ),
            ([(0, 0), (300, 0), (0, 300), (0, 0)], &[]),
            ([(0, 0), (5, 5), (30, 5), (40, 0)], &[]),
        ];
        for (curve, expected) in cases {
            let mut points = Vec::new();
            split_cubic(curve, &mut |point| points.push(point));
            assert_eq!(points, expected, "{curve:?}");
        }
    }
}
