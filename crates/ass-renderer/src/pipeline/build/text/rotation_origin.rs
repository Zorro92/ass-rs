//! The default rotation centre of an event without `\org`, as libass's
//! `calculate_rotation_params` picks it: the `\pos` point of a positioned
//! event, otherwise the point of the event's box that its alignment names.

use crate::pipeline::{IntermediateLayer, TextEffect};

/// The box around every run of an event, in screen pixels.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct EventBox {
    bounds: Option<(f32, f32, f32, f32)>,
}

impl EventBox {
    /// Grow the box to cover a run at `(x, y)` of `width` by `height`.
    pub(super) fn include(&mut self, x: f32, y: f32, width: f32, height: f32) {
        let (x1, y1) = (x + width, y + height);
        self.bounds = Some(match self.bounds {
            Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x1), d.max(y1)),
            None => (x, y, x1, y1),
        });
    }

    /// The point of the box that numpad `alignment` names: left, centre or
    /// right, and bottom (1-3), middle (4-6) or top (7-9).
    pub(super) fn alignment_point(&self, alignment: u8) -> Option<(f32, f32)> {
        let (x0, y0, x1, y1) = self.bounds?;
        let x = match alignment % 3 {
            1 => x0,
            0 => x1,
            _ => (x0 + x1) / 2.0,
        };
        let y = match alignment {
            1..=3 => y1,
            7..=9 => y0,
            _ => (y0 + y1) / 2.0,
        };
        Some((x, y))
    }
}

/// Give every rotation without an `\org` centre the centre `origin`.
pub(super) fn set_default_rotation_origin(layers: &mut [IntermediateLayer], origin: (f32, f32)) {
    for layer in layers {
        if let IntermediateLayer::Text(text) = layer {
            for effect in &mut text.effects {
                if let TextEffect::Rotation {
                    origin: centre @ None,
                    ..
                } = effect
                {
                    *centre = Some(origin);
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
        let mut event = EventBox::default();
        assert_eq!(event.alignment_point(5), None);
        event.include(10.0, 20.0, 100.0, 40.0);
        event.include(30.0, 60.0, 20.0, 40.0);
        assert_eq!(event.alignment_point(1), Some((10.0, 100.0)));
        assert_eq!(event.alignment_point(2), Some((60.0, 100.0)));
        assert_eq!(event.alignment_point(6), Some((110.0, 60.0)));
        assert_eq!(event.alignment_point(7), Some((10.0, 20.0)));
        assert_eq!(event.alignment_point(9), Some((110.0, 20.0)));
    }
}
