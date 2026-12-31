//! Backend-agnostic geometry helpers shared across rendering backends.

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
