//! The drawing of a `\clip`/`\iclip` in frame pixels.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use tiny_skia::{Path, PathSegment, Point, Transform};

use crate::pipeline::outline::{SourceOutline, UNITS};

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
    /// Scale the drawing's `outline` by the PlayRes-to-frame `screen_scale` and
    /// divide it by `2^(level - 1)`.
    #[must_use]
    pub fn new(
        outline: Option<&SourceOutline>,
        level: i32,
        screen_scale: (f32, f32),
        inverse: bool,
    ) -> Self {
        let unit = level_unit(level) / UNITS as f32;
        let path = outline.filter(|_| unit > 0.0).and_then(|outline| {
            outline.path().clone().transform(Transform::from_scale(
                screen_scale.0 * unit,
                screen_scale.1 * unit,
            ))
        });
        Self {
            key: path.as_ref().map_or_else(|| Arc::from([]), path_key),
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

/// The verbs and coordinate bits of `path`, in order.
fn path_key(path: &Path) -> Arc<[u32]> {
    let mut key = Vec::new();
    let mut push = |verb: u32, points: &[Point]| {
        key.push(verb);
        key.extend(points.iter().flat_map(|p| [p.x.to_bits(), p.y.to_bits()]));
    };
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => push(0, &[p]),
            PathSegment::LineTo(p) => push(1, &[p]),
            PathSegment::QuadTo(c, p) => push(2, &[c, p]),
            PathSegment::CubicTo(c1, c2, p) => push(3, &[c1, c2, p]),
            PathSegment::Close => push(4, &[]),
        }
    }
    key.into()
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
