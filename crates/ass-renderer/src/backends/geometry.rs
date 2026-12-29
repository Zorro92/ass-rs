//! Backend-agnostic geometry helpers shared across rendering backends.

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
