//! The drawing of a `\clip`/`\iclip`.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use crate::pipeline::outline::{SourceOutline, UNITS};

/// A shape that cuts a layer: `\clip` keeps what lies inside it, `\iclip`
/// what lies outside.
#[derive(Clone, Debug)]
pub struct ClipShape {
    /// The outline from the corner of the frame, or `None` for a drawing that
    /// has nothing inside it.
    pub outline: Option<Arc<SourceOutline>>,
    /// The width and height of the outline's units in pixels.
    pub scale: (f64, f64),
    /// Keep the outside instead of the inside.
    pub inverse: bool,
}

impl ClipShape {
    /// The drawing with this `outline`, scaled by the PlayRes-to-frame
    /// `screen_scale` and divided by `2^(level - 1)`.
    #[must_use]
    pub fn new(
        outline: Option<&Arc<SourceOutline>>,
        level: i32,
        screen_scale: (f32, f32),
        inverse: bool,
    ) -> Self {
        let unit = f64::from(level_unit(level)) / UNITS;
        let (width, height) = screen_scale;
        Self {
            outline: outline.filter(|_| unit > 0.0).cloned(),
            scale: (f64::from(width) * unit, f64::from(height) * unit),
            inverse,
        }
    }
}

/// The size of a drawing unit at `level`, `1 / 2^(level - 1)`. libass shifts a
/// 32-bit integer for it, so levels like 0 overflow and shrink the drawing to
/// nothing.
pub(super) fn level_unit(level: i32) -> f32 {
    let divisor = 1_i32.wrapping_shl(level.wrapping_sub(1) as u32);
    if divisor > 0 {
        1.0 / divisor as f32
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::level_unit;

    #[test]
    fn each_level_halves_the_unit() {
        assert_eq!([1, 2, 4].map(level_unit), [1.0, 0.5, 0.125]);
        assert_eq!([0, 32].map(level_unit), [0.0, 0.0]);
        assert_eq!(level_unit(33), 1.0, "the shift wraps like libass's");
    }
}
