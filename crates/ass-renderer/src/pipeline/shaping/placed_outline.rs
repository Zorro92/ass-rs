//! Outlines of single glyphs with their places in a text.

use tiny_skia::{Path, Point, Transform};

/// The outline of one glyph of a text and where it goes, from the start of
/// the text on the baseline.
#[derive(Clone)]
pub(super) struct PlacedOutline {
    /// The outline around the glyph's own origin.
    pub(super) path: Path,
    /// The glyph's origin.
    pub(super) pen: Point,
}

impl PlacedOutline {
    /// The outline from the start of the text.
    pub(super) fn into_path(self) -> Option<Path> {
        let Self { path, pen } = self;
        path.transform(Transform::from_translate(pen.x, pen.y))
    }
}
