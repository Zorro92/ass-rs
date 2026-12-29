//! Outlines of single glyphs with their places in a text.

use tiny_skia::{Path, Point, Transform};

/// The outline of one glyph of a text and where it goes, from the start of
/// the text on the baseline.
#[derive(Clone)]
pub(crate) struct PlacedOutline {
    /// The outline around the glyph's own origin.
    pub(crate) path: Path,
    /// The glyph's origin.
    pub(crate) pen: Point,
    /// The width and height of what is a pixel at the size that libass loads
    /// the outline at, or a unit of a drawing. It rounds by it.
    pub(crate) unit: (f32, f32),
}

impl PlacedOutline {
    /// The outline from the start of the text.
    pub(super) fn into_path(self) -> Option<Path> {
        let Self { path, pen, .. } = self;
        path.transform(Transform::from_translate(pen.x, pen.y))
    }
}
