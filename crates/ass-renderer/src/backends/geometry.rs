//! Backend-agnostic geometry helpers shared across rendering backends.

use tiny_skia::Transform;

/// Merge positioned glyph outlines into a single path under one transform.
///
/// Lets a layer's glyphs be stroked and filled in one rasterizer pass instead of
/// one per glyph — the per-call setup of `fill_path`/`PathStroker` and the path
/// clones dominate per-frame cost on glyph-dense animated scenes. For
/// non-overlapping glyphs (normal text) the merged Winding fill/stroke is
/// pixel-identical to filling each glyph separately. Returns `None` if no glyph
/// produced geometry.
pub(crate) fn merge_transformed(
    paths: &[tiny_skia::Path],
    transform: Transform,
) -> Option<tiny_skia::Path> {
    let mut builder = tiny_skia::PathBuilder::new();
    for path in paths {
        if let Some(transformed) = path.clone().transform(transform) {
            builder.push_path(&transformed);
        }
    }
    builder.finish()
}

/// libass's `\fax`/`\fay` shear of a run, in run coordinates (x from the
/// pen's start, y from the baseline) before `\fscx`/`\fscy`: x moves by
/// `fax * (y + ascent)`, keeping the ascender line in place, and y by
/// `fay * x`, keeping the run's start in place (`calc_transform_matrix` and
/// `apply_baseline_shear`).
pub(crate) fn run_shear(fax: f32, fay: f32, ascent: f32) -> Transform {
    Transform::from_row(1.0, fay, fax, 1.0, fax * ascent, 0.0)
}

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

/// Project a screen-space path through a 3D rotation (`\frx`/`\fry`) and a pinhole
/// perspective division about `(cx, cy)`, mirroring libass's transform matrix
/// (RX then RY about a camera at distance `dist`). `\frz` is applied beforehand as
/// a 2D rotation, matching libass's RZ->RX->RY order. Returns `None` if the
/// projected outline is empty.
#[cfg(not(feature = "nostd"))]
pub(crate) fn project_path_3d(
    path: &tiny_skia::Path,
    frx_rad: f32,
    fry_rad: f32,
    cx: f32,
    cy: f32,
    dist: f32,
) -> Option<tiny_skia::Path> {
    use tiny_skia::{PathSegment, Point};
    // libass: sx = -sin(frx), cx = cos(frx); sy = sin(fry), cy = cos(fry).
    let (sfx, cfx) = (-frx_rad.sin(), frx_rad.cos());
    let (sfy, cfy) = (fry_rad.sin(), fry_rad.cos());
    let project = |p: Point| -> Point {
        let dx = p.x - cx;
        let dy = p.y - cy;
        // The glyph starts in the z=0 plane; rotate about X then Y.
        let z3 = dy * sfx; // depth after \frx
        let y3 = dy * cfx; // y after \frx
        let x4 = dx * cfy - z3 * sfy;
        let z4 = dx * sfy + z3 * cfy;
        // Perspective divide by the camera distance (libass adds dist to z).
        let zf = (z4 + dist).max(0.1);
        Point::from_xy(cx + x4 * dist / zf, cy + y3 * dist / zf)
    };
    let mut pb = tiny_skia::PathBuilder::new();
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                let q = project(p);
                pb.move_to(q.x, q.y);
            }
            PathSegment::LineTo(p) => {
                let q = project(p);
                pb.line_to(q.x, q.y);
            }
            PathSegment::QuadTo(a, b) => {
                let (qa, qb) = (project(a), project(b));
                pb.quad_to(qa.x, qa.y, qb.x, qb.y);
            }
            PathSegment::CubicTo(a, b, c) => {
                let (qa, qb, qc) = (project(a), project(b), project(c));
                pb.cubic_to(qa.x, qa.y, qb.x, qb.y, qc.x, qc.y);
            }
            PathSegment::Close => pb.close(),
        }
    }
    pb.finish()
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
