//! Outlines of single glyphs with their places in a text.

use tiny_skia::{Path, PathBuilder, Point, Transform};

/// The outline of one glyph of a text and where it goes, from the start of
/// the text on the baseline.
#[derive(Clone)]
pub(crate) struct PlacedOutline {
    /// The outline around the glyph's own origin.
    pub(crate) path: Path,
    /// The glyph's origin.
    pub(crate) pen: Point,
}

impl PlacedOutline {
    /// The middle of the outline's bounds, from the glyph's origin.
    pub(crate) fn middle(&self) -> Point {
        let bounds = self.path.bounds();
        Point::from_xy(
            bounds.left() / 2.0 + bounds.right() / 2.0,
            bounds.top() / 2.0 + bounds.bottom() / 2.0,
        )
    }

    /// The outline from the start of the text.
    pub(super) fn into_path(self) -> Option<Path> {
        let Self { path, pen } = self;
        path.transform(Transform::from_translate(pen.x, pen.y))
    }
}

/// The `outlines` as one, or `None` when there is nothing to draw.
pub(crate) fn merged(outlines: impl IntoIterator<Item = PlacedOutline>) -> Option<Path> {
    let mut all = PathBuilder::new();
    for outline in outlines {
        if let Some(path) = outline.into_path() {
            all.push_path(&path);
        }
    }
    all.finish()
}
