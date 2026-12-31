//! Where a run is in its event and what it is seen from, as libass's
//! `ass_render_event` and `calculate_rotation_params` give them to every
//! glyph.
//!
//! The parts are kept apart rather than added up. What is halfway between two
//! steps goes to the one that libass takes only when the same numbers are
//! added in the same order.

/// The place of a run, and the point that its event is turned about.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RunView {
    /// The point of the screen that the event is laid out from, in square
    /// pixels.
    pub origin: (f64, f64),
    /// The way from there to the start of the run on its baseline, in pixels:
    /// a whole number of 64ths.
    pub pen: (f64, f64),
    /// The way to `origin` from the point that `\frx`, `\fry` and `\frz` turn
    /// the event about, and on by the offset of the run's shadow. This too is
    /// a whole number of 64ths of a pixel.
    pub from_centre: (f64, f64),
    /// How far away the run is seen from, in pixels.
    pub camera: f64,
}

/// `\fax` and `\fay`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shear {
    /// `\fax`
    pub x: f64,
    /// `\fay`
    pub y: f64,
    /// The width and height that the glyphs have before they are sheared, of
    /// which only the ratio counts.
    pub scale: (f64, f64),
}

impl Default for Shear {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: (1.0, 1.0),
        }
    }
}

impl Shear {
    /// How far to the right a point of a glyph moves for every pixel that it
    /// is lower.
    pub(crate) fn across(&self) -> f64 {
        self.x * self.scale.0 / self.scale.1
    }

    /// How far down a point of a glyph moves for every pixel that it is
    /// further right.
    pub(crate) fn down(&self) -> f64 {
        self.y * self.scale.1 / self.scale.0
    }

    /// The same for the baseline that the glyphs stand on.
    pub(crate) fn climb(&self) -> f64 {
        self.y / self.scale.0 * self.scale.1
    }
}
