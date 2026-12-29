//! What a run is shaped with besides its font family and size.

/// The style of the face a run is shaped with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ShapeStyle {
    /// Prefer a bold face.
    pub bold: bool,
    /// Prefer an italic face.
    pub italic: bool,
}
