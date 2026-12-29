//! A `\p` drawing laid out as one glyph of a text run, as libass does.
//!
//! libass keeps the drawing's own origin: x counts from the pen, and y = 0
//! sits one bounding-box height (less `\pbo`) above the baseline. The glyph's
//! advance is the bounding-box width, its ascent the bounding-box height less
//! `\pbo`, and its descent `\pbo`. `\pN` divides the coordinates by `2^(N-1)`,
//! and `\fscx`/`\fscy` and the PlayRes-to-frame scale multiply them. The
//! advance, ascent and descent are then rounded to 64ths of a pixel.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{sync::Arc, vec::Vec};

use tiny_skia::{Path, PathSegment, Point, Transform};

use super::clip_shape::level_unit;
use super::DrawingOutline;
use crate::pipeline::shaping::ShapedText;
use crate::utils::to_64ths;

/// A drawing ready to render in place of a run's shaped glyphs.
#[derive(Clone, Debug)]
pub struct DrawingShape {
    /// Outline in screen pixels, with x from the pen and y from the baseline,
    /// or `None` for a drawing that only takes up room.
    pub path: Option<Path>,
    /// Horizontal advance: the scaled bounding-box width.
    pub advance: f32,
    /// Height above the baseline.
    pub ascent: f32,
    /// Depth below the baseline, from `\pbo`.
    pub descent: f32,
    /// The width and height of a drawing unit in screen pixels, which the
    /// places of the outline's edges are rounded by.
    pub unit: (f32, f32),
    /// The outline's verbs and point bits, for cache keys.
    pub key: Arc<[u32]>,
}

impl DrawingShape {
    /// Lay out `outline` (in drawing units) at `\p` level `level`, scaled by
    /// `scale_x`/`scale_y` and lowered by `pbo` drawing units.
    #[must_use]
    pub fn new(outline: &DrawingOutline, level: u8, scale_x: f32, scale_y: f32, pbo: f32) -> Self {
        let unit = level_unit(i32::from(level));
        let (sx, sy) = (scale_x * unit, scale_y * unit);
        let bounds = outline.bounds;
        let ascent_units = bounds.height() - pbo;
        let place = Transform::from_row(sx, 0.0, 0.0, sy, 0.0, -ascent_units * sy);
        let path = outline.path.clone();
        Self::placed(
            path.and_then(|path| path.transform(place)),
            (sx, sy),
            to_64ths(bounds.width() * sx),
            to_64ths(ascent_units * sy),
            to_64ths(pbo * sy),
        )
    }

    /// A drawing whose outline `path` is already in place: in screen pixels,
    /// with x from the pen and y from the baseline. `unit` is the size of a
    /// drawing unit.
    #[must_use]
    pub fn placed(
        path: Option<Path>,
        unit: (f32, f32),
        advance: f32,
        ascent: f32,
        descent: f32,
    ) -> Self {
        Self {
            unit,
            advance,
            ascent,
            descent,
            key: path.as_ref().map_or_else(|| Arc::from([]), outline_key),
            path,
        }
    }

    /// The run metrics the layout and the backend read in place of shaping.
    #[must_use]
    pub fn shaped(&self) -> ShapedText {
        let (ink_min, ink_max) = self.ink();
        ShapedText {
            glyphs: Vec::new(),
            width: self.advance,
            height: self.ascent + self.descent,
            baseline: self.ascent,
            font_size: self.ascent + self.descent,
            ascent: self.ascent,
            descent: -self.descent,
            ink_min,
            ink_max,
        }
    }

    /// Left and right edge of what is drawn, from the pen.
    pub(crate) fn ink(&self) -> (f32, f32) {
        let bounds = self.path.as_ref().map(Path::bounds);
        bounds.map_or((0.0, 0.0), |bounds| (bounds.left(), bounds.right()))
    }
}

/// The verbs and coordinate bits of `path`, in order.
pub(super) fn outline_key(path: &Path) -> Arc<[u32]> {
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
