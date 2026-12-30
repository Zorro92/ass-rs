//! The point an event turns about, as libass's `calculate_rotation_params`
//! picks it: its first `\org`, else the point of the event's box that its
//! alignment names, which is at the `\pos` of a positioned event.

use crate::pipeline::{IntermediateLayer, TextEffect};
use crate::utils::to_64ths;

/// Turn every run about the event's `centre`, which its rotation holds an
/// offset from. The centre is whole 64ths of a pixel away from the runs of an
/// event that is laid out from `origin`.
pub(super) fn set_rotation_centre(
    layers: &mut [IntermediateLayer],
    centre: (f64, f64),
    origin: (f64, f64),
) {
    for layer in layers {
        if let IntermediateLayer::Text(text) = layer {
            for effect in &mut text.effects {
                if let TextEffect::Rotation {
                    origin: Some((x, y)),
                    ..
                } = effect
                {
                    *x = origin.0 - to_64ths(origin.0 - centre.0 - *x);
                    *y = to_64ths(origin.1) - to_64ths(origin.1 - centre.1 - *y);
                }
            }
        }
    }
}
