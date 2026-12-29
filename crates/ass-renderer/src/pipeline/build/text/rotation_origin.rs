//! The point an event turns about, as libass's `calculate_rotation_params`
//! picks it: its first `\org`, else the `\pos` point of a positioned event
//! that no effect moves, else the point of the event's box that its alignment
//! names.

use crate::pipeline::{IntermediateLayer, TextEffect};

/// The box around an event, in square pixels: as high as all of its lines, and
/// as wide as those with something on them.
#[derive(Clone, Copy, Debug)]
pub(super) struct EventBox {
    top: f32,
    height: f32,
    sides: Option<(f32, f32)>,
}

impl EventBox {
    /// The box of an event whose lines start at `top` and are `height` high
    /// together.
    pub(super) const fn new(top: f32, height: f32) -> Self {
        Self {
            top,
            height,
            sides: None,
        }
    }

    /// Widen the box to cover a line from `left` to `right`.
    pub(super) fn include(&mut self, left: f32, right: f32) {
        self.sides = Some(match self.sides {
            Some((x0, x1)) => (x0.min(left), x1.max(right)),
            None => (left, right),
        });
    }

    /// The point of the box that numpad `alignment` names: left, centre or
    /// right, and bottom (1-3), middle (4-6) or top (7-9).
    pub(super) fn alignment_point(&self, alignment: u8) -> Option<(f32, f32)> {
        let (x0, x1) = self.sides?;
        let x = match alignment % 3 {
            1 => x0,
            0 => x1,
            _ => (x0 + x1) / 2.0,
        };
        let y = match alignment {
            1..=3 => self.top + self.height,
            7..=9 => self.top,
            _ => self.top + self.height / 2.0,
        };
        Some((x, y))
    }
}

/// Turn every run about the event's `centre`, which its rotation holds an
/// offset from.
pub(super) fn set_rotation_centre(layers: &mut [IntermediateLayer], centre: (f32, f32)) {
    for layer in layers {
        if let IntermediateLayer::Text(text) = layer {
            for effect in &mut text.effects {
                if let TextEffect::Rotation {
                    origin: Some((x, y)),
                    ..
                } = effect
                {
                    *x += centre.0;
                    *y += centre.1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::EventBox;

    #[test]
    fn alignment_points_follow_the_numpad() {
        let mut event = EventBox::new(20.0, 80.0);
        assert_eq!(event.alignment_point(5), None);
        event.include(10.0, 110.0);
        event.include(30.0, 50.0);
        assert_eq!(event.alignment_point(1), Some((10.0, 100.0)));
        assert_eq!(event.alignment_point(2), Some((60.0, 100.0)));
        assert_eq!(event.alignment_point(6), Some((110.0, 60.0)));
        assert_eq!(event.alignment_point(7), Some((10.0, 20.0)));
        assert_eq!(event.alignment_point(9), Some((110.0, 20.0)));
    }
}
