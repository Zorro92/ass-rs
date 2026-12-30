//! The point an event turns about, as libass's `calculate_rotation_params`
//! picks it: its first `\org`, else the point of the event's box that its
//! alignment names, which is at the `\pos` of a positioned event.

use super::border::RunBorder;
use super::position::EventBox;
use super::Scales;
use crate::pipeline::RunView;
use crate::utils::to_64ths;

/// The distance between the camera of `\frx` and `\fry` and the text, in
/// pixels of the video (libass's 20000 64ths).
const CAMERA_DISTANCE: f64 = 20000.0 / 64.0;

/// Where an event is laid out from and what it turns about, in square pixels.
pub(super) struct EventCentre {
    pub(super) origin: (f64, f64),
    centre: (f64, f64),
}

impl EventCentre {
    /// The centre of an event with this `box` and `\org` that is laid out from
    /// `origin`.
    pub(super) fn new(
        origin: (f64, f64),
        event: &EventBox,
        alignment: u8,
        org: Option<(f64, f64)>,
        scales: &Scales,
    ) -> Self {
        let centre = match org {
            Some((x, y)) => (scales.column(x), scales.row(y)),
            None => {
                let (x, y) = event.point(alignment);
                (origin.0 + x, origin.1 + y)
            }
        };
        Self { origin, centre }
    }

    /// The view of a run that starts at `pen` from the event's origin. As in
    /// VSFilter and libass, a run with a shadow turns about a point that lies
    /// the shadow's offset up and to the left of the event's centre.
    pub(super) fn run_view(&self, pen: (f64, f64), border: &RunBorder, scales: &Scales) -> RunView {
        let (origin, centre) = (self.origin, self.centre);
        let (shadow_x, shadow_y) = border.shadow;
        RunView {
            origin,
            pen,
            from_centre: (
                to_64ths(origin.0 - centre.0 + shadow_x / scales.aspect),
                to_64ths(origin.1 - centre.1 + shadow_y),
            ),
            camera: CAMERA_DISTANCE * scales.layout.1,
        }
    }
}
