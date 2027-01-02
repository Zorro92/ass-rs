//! One of the two outlines that a border is made of.

use super::vector::Place;
use super::{WholePath, MAX_PLACE};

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
    done: WholePath,
    /// The points of the current contour, whose last segment ends at the first.
    points: Vec<Place>,
    segments: Vec<Segment>,
    /// Whether a point lay too far away.
    is_too_large: bool,
}

impl Side {
    /// Allow for joints and curves without reserving an entire large drawing.
    pub(super) fn with_capacity(points: usize) -> Self {
        let count = points.min(128) * 2;
        Self {
            points: Vec::with_capacity(count),
            segments: Vec::with_capacity(count),
            ..Self::default()
        }
    }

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

    /// End the contour with the first point.
    pub(super) fn close(&mut self) {
        self.done
            .reserve_contour(self.segments.len(), self.points.len());
        let point = |index: usize| {
            let place = self.points[index % self.points.len()];
            (place.x, place.y)
        };
        let mut at = 0;
        for &segment in &self.segments {
            if at == 0 {
                self.done.move_to(point(0));
            }
            let end = at + segment as usize;
            match segment {
                Segment::Line => self.done.line_to(point(end)),
                Segment::Quadratic => self.done.quad_to(point(at + 1), point(end)),
                Segment::Cubic => self.done.cubic_to(point(at + 1), point(at + 2), point(end)),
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
    pub(super) fn finish(self) -> Option<WholePath> {
        (!self.is_too_large && !self.done.is_empty()).then_some(self.done)
    }
}
