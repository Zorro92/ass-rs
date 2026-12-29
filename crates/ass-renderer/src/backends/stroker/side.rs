//! One of the two outlines that a border is made of.

use tiny_skia::{Path, PathBuilder};

use super::vector::Place;

/// The largest coordinate that an outline may have, as in libass.
pub(super) const MAX_PLACE: i32 = (1 << 28) - 1;

/// What leads from a point of an outline to the next one, as the number of
/// points it takes with the first.
#[derive(Clone, Copy)]
pub(super) enum Segment {
    Line = 1,
    Quadratic = 2,
    Cubic = 3,
}

/// An outline that grows contour by contour.
#[derive(Default)]
pub(super) struct Side {
    done: PathBuilder,
    /// The points of the current contour, whose last segment ends at the first.
    points: Vec<Place>,
    segments: Vec<Segment>,
    /// Whether a point lay too far away.
    is_too_large: bool,
}

impl Side {
    /// Start a `segment` at `place`.
    pub(super) fn begin(&mut self, place: Place, segment: Segment) {
        self.control(place);
        self.segments.push(segment);
    }

    /// Add a control point of the current segment.
    pub(super) fn control(&mut self, place: Place) {
        let is_far = |along: i32| along.unsigned_abs() > MAX_PLACE.unsigned_abs();
        self.is_too_large |= is_far(place.x) || is_far(place.y);
        self.points.push(place);
    }

    /// Move the first point of the contour to `place`.
    pub(super) fn replace_first(&mut self, place: Place) {
        if let Some(first) = self.points.first_mut() {
            *first = place;
        }
    }

    /// End the contour with the first point, in units of the size `unit`.
    pub(super) fn close(&mut self, unit: (f64, f64)) {
        let point = |index: usize| {
            let place = self.points[index % self.points.len()];
            let along = |place: i32, unit: f64| (f64::from(place) * unit) as f32;
            (along(place.x, unit.0), along(place.y, unit.1))
        };
        let mut at = 0;
        for &segment in &self.segments {
            if at == 0 {
                let (x, y) = point(0);
                self.done.move_to(x, y);
            }
            let end = at + segment as usize;
            let (x, y) = point(end);
            match segment {
                Segment::Line => self.done.line_to(x, y),
                Segment::Quadratic => {
                    let (cx, cy) = point(at + 1);
                    self.done.quad_to(cx, cy, x, y);
                }
                Segment::Cubic => {
                    let ((ax, ay), (bx, by)) = (point(at + 1), point(at + 2));
                    self.done.cubic_to(ax, ay, bx, by, x, y);
                }
            }
            at = end;
        }
        if at > 0 {
            self.done.close();
        }
        self.points.clear();
        self.segments.clear();
    }

    /// The outline, unless it is empty or too large.
    pub(super) fn finish(self) -> Option<Path> {
        self.done.finish().filter(|_| !self.is_too_large)
    }
}
