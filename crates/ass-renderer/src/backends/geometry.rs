//! Backend-agnostic geometry helpers shared across rendering backends.

use tiny_skia::Transform;

/// The least border width along one axis, in pixels: libass's outline unit.
#[cfg(not(feature = "nostd"))]
const MIN_WIDTH: f32 = 1.0 / 64.0;

/// Stroke a glyph path to its outline, growing it outward by `wx` horizontally
/// and `wy` vertically (`\xbord`/`\ybord`). tiny-skia strokes uniformly, so an
/// asymmetric border is produced by stroking in a stretched space and scaling
/// back. The symmetric case (`wx == wy`, almost all content) is a plain
/// uniform stroke. The stroke width is doubled to match libass's outward grow,
/// and goes round corners as libass's does.
#[cfg(not(feature = "nostd"))]
pub(crate) fn stroke_outline(path: &tiny_skia::Path, wx: f32, wy: f32) -> Option<tiny_skia::Path> {
    let mk = |w: f32| tiny_skia::Stroke {
        width: w * 2.0,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        ..Default::default()
    };
    let mut stroker = tiny_skia::PathStroker::new();
    if (wx - wy).abs() < 0.05 {
        return stroker.stroke(path, &mk(wx.max(wy)), 1.0);
    }
    // A border along one axis only is a hair wide along the other.
    let (wx, wy) = (wx.max(MIN_WIDTH), wy.max(MIN_WIDTH));
    // Stroke uniformly with the larger width in a space that stretches the
    // other axis to it, then undo the stretch. The stroker leaves gaps along
    // strongly stretched curves, so they become lines first.
    let width = wx.max(wy);
    let (sx, sy) = (width / wx, width / wy);
    let stretched = flatten_curves(path)?.transform(Transform::from_scale(sx, sy))?;
    let stroked = stroker.stroke(&stretched, &mk(width), 1.0)?;
    stroked.transform(Transform::from_scale(1.0 / sx, 1.0 / sy))
}

/// `path` with its curves replaced by lines at most 1/16 px away from them.
#[cfg(not(feature = "nostd"))]
fn flatten_curves(path: &tiny_skia::Path) -> Option<tiny_skia::Path> {
    use tiny_skia::{PathSegment, Point};

    /// How far the control point `b` bends the curve away from `a` to `c`.
    fn bend(a: Point, b: Point, c: Point) -> f32 {
        (a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y)
    }

    let mut builder = tiny_skia::PathBuilder::new();
    let (mut start, mut pen) = (Point::zero(), Point::zero());
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(to) => {
                builder.move_to(to.x, to.y);
                (start, pen) = (to, to);
            }
            PathSegment::LineTo(to) => {
                builder.line_to(to.x, to.y);
                pen = to;
            }
            PathSegment::QuadTo(c, to) => {
                let steps = (4.0 * bend(pen, c, to)).sqrt().ceil().max(1.0);
                for step in 1..=steps as u32 {
                    let t = step as f32 / steps;
                    let (a, b, d) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
                    builder.line_to(
                        a * pen.x + b * c.x + d * to.x,
                        a * pen.y + b * c.y + d * to.y,
                    );
                }
                pen = to;
            }
            PathSegment::CubicTo(c1, c2, to) => {
                let bend = bend(pen, c1, c2).max(bend(c1, c2, to));
                let steps = (12.0 * bend).sqrt().ceil().max(1.0);
                for step in 1..=steps as u32 {
                    let t = step as f32 / steps;
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    builder.line_to(
                        a * pen.x + b * c1.x + c * c2.x + d * to.x,
                        a * pen.y + b * c1.y + c * c2.y + d * to.y,
                    );
                }
                pen = to;
            }
            PathSegment::Close => {
                builder.close();
                pen = start;
            }
        }
    }
    builder.finish()
}

/// `path` with each of its points moved to where `map` says, or `None` when
/// that is nowhere for one of them or nothing is left of the path.
pub(crate) fn map_points(
    path: &tiny_skia::Path,
    map: impl Fn(tiny_skia::Point) -> Option<tiny_skia::Point>,
) -> Option<tiny_skia::Path> {
    use tiny_skia::PathSegment;

    let mut mapped = tiny_skia::PathBuilder::new();
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(to) => {
                let to = map(to)?;
                mapped.move_to(to.x, to.y);
            }
            PathSegment::LineTo(to) => {
                let to = map(to)?;
                mapped.line_to(to.x, to.y);
            }
            PathSegment::QuadTo(c, to) => {
                let (c, to) = (map(c)?, map(to)?);
                mapped.quad_to(c.x, c.y, to.x, to.y);
            }
            PathSegment::CubicTo(c1, c2, to) => {
                let (c1, c2, to) = (map(c1)?, map(c2)?, map(to)?);
                mapped.cubic_to(c1.x, c1.y, c2.x, c2.y, to.x, to.y);
            }
            PathSegment::Close => mapped.close(),
        }
    }
    mapped.finish()
}

/// The `paths` as one, or `None` when there is nothing to draw.
pub(crate) fn joined<'a>(
    paths: impl IntoIterator<Item = &'a tiny_skia::Path>,
) -> Option<tiny_skia::Path> {
    let mut all = tiny_skia::PathBuilder::new();
    for path in paths {
        all.push_path(path);
    }
    all.finish()
}

/// The smallest rectangle holding every path, or `None` without paths.
pub(crate) fn paths_bounds(paths: &[tiny_skia::Path]) -> Option<tiny_skia::Rect> {
    paths.iter().map(tiny_skia::Path::bounds).reduce(|a, b| {
        tiny_skia::Rect::from_ltrb(
            a.left().min(b.left()),
            a.top().min(b.top()),
            a.right().max(b.right()),
            a.bottom().max(b.bottom()),
        )
        .unwrap_or(a)
    })
}
