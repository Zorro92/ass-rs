//! The drawing of a `\clip`/`\iclip` in frame pixels.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use tiny_skia::{Path, Transform};

use super::shape::outline_key;

/// A shape that cuts a layer: `\clip` keeps what lies inside it, `\iclip`
/// what lies outside.
#[derive(Clone, Debug)]
pub struct ClipShape {
    /// Outline in frame pixels, or `None` for a drawing without one, which
    /// has nothing inside it.
    pub path: Option<Path>,
    /// Keep the outside instead of the inside.
    pub inverse: bool,
    /// The outline's verbs and point bits, for cache keys.
    pub key: Arc<[u32]>,
}

impl ClipShape {
    /// Scale `outline` (in drawing units) by the PlayRes-to-frame
    /// `screen_scale` and divide it by `2^(level - 1)`.
    #[must_use]
    pub fn new(outline: Option<Path>, level: i32, screen_scale: (f32, f32), inverse: bool) -> Self {
        let unit = level_unit(level);
        let path = outline.filter(|_| unit > 0.0).and_then(|outline| {
            outline.transform(Transform::from_scale(
                screen_scale.0 * unit,
                screen_scale.1 * unit,
            ))
        });
        Self {
            key: path.as_ref().map_or_else(|| Arc::from([]), outline_key),
            path,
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
