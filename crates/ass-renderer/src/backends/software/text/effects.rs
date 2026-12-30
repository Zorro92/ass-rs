//! A text run's effects, sorted by what the software backend does with them.

use std::sync::Arc;

use crate::backends::coverage::clip::ClipRect;
use crate::pipeline::drawing::ClipShape;
use crate::pipeline::shaping::{run_stretch, REGULAR};
use crate::pipeline::{TextData, TextEffect};

/// The widest blur that is drawn, in screen pixels. libass's `\blur100` only
/// passes it when the picture is ten times larger than the script's, and needs
/// gigabytes when it is hundreds of times larger.
const MAX_BLUR: f32 = 1024.0;

/// A straight RGBA colour.
pub(super) type Colour = [u8; 4];

/// `\frx`, `\fry` and `\frz` in degrees, the point the run turns about, and the
/// distance of the camera.
#[derive(Clone, Copy)]
pub(super) struct Rotation {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    pub(super) origin: Option<(f32, f32)>,
    pub(super) camera: f32,
}

/// The effects of one [`TextData`], each at most once.
pub(super) struct RunEffects {
    pub(super) weight: u16,
    pub(super) italic: bool,
    /// `\blur` radius across and down in screen pixels, 0 without one.
    pub(super) blur: (f32, f32),
    /// `\be` passes.
    pub(super) edge_blur: u32,
    /// Border colour and its width along each axis.
    pub(super) border: Option<(Colour, f32, f32)>,
    /// Shadow colour and offset.
    pub(super) shadow: Option<(Colour, f32, f32)>,
    /// How much of the syllable is sung, and the colour of the rest.
    pub(super) karaoke: Option<(f32, Colour)>,
    pub(super) rotation: Option<Rotation>,
    /// How much wider than shaped the run is drawn.
    pub(super) stretch: f32,
    /// `\fax` and `\fay`.
    pub(super) shear: (f32, f32),
    pub(super) clip: Option<ClipRect>,
    pub(super) clip_shape: Option<Arc<ClipShape>>,
    /// How many pixels the run is moved down once it is clipped.
    pub(super) shift: i32,
}

impl RunEffects {
    pub(super) fn of(data: &TextData) -> Self {
        Self {
            shift: data.shift,
            ..Self::with(&data.effects)
        }
    }

    /// The effects of a run with these `effects`.
    pub(super) fn with(effects: &[TextEffect]) -> Self {
        let mut run = Self {
            weight: REGULAR,
            italic: false,
            blur: (0.0, 0.0),
            edge_blur: 0,
            border: None,
            shadow: None,
            karaoke: None,
            rotation: None,
            stretch: 1.0,
            shear: (0.0, 0.0),
            clip: None,
            clip_shape: None,
            shift: 0,
        };
        for effect in effects {
            run.set(effect);
        }
        run
    }

    fn set(&mut self, effect: &TextEffect) {
        match *effect {
            TextEffect::Weight(weight) => self.weight = weight,
            TextEffect::Italic => self.italic = true,
            TextEffect::Underline | TextEffect::Strikethrough => {}
            TextEffect::Outline {
                color,
                width_x,
                width_y,
            } => self.border = Some((color, width_x, width_y)),
            TextEffect::Shadow {
                color,
                x_offset,
                y_offset,
            } => self.shadow = Some((color, x_offset, y_offset)),
            TextEffect::Blur { radius_x, radius_y } => {
                self.blur = (radius_x.min(MAX_BLUR), radius_y.min(MAX_BLUR));
            }
            TextEffect::EdgeBlur { radius } => {
                self.edge_blur = crate::pipeline::edge_blur::passes(radius);
            }
            TextEffect::Karaoke {
                progress,
                secondary,
                ..
            } => self.karaoke = Some((progress, secondary)),
            TextEffect::Rotation {
                x,
                y,
                z,
                origin,
                camera,
            } => {
                self.rotation = Some(Rotation {
                    x,
                    y,
                    z,
                    origin,
                    camera,
                });
            }
            TextEffect::Shear { x, y } => self.shear = (x, y),
            TextEffect::Scale { x, y } => self.stretch = run_stretch(x, y),
            TextEffect::Clip {
                x1,
                y1,
                x2,
                y2,
                inverse,
            } => self.clip = Some(ClipRect::from_corners(x1, y1, x2, y2, inverse)),
            TextEffect::ClipDrawing(ref shape) => self.clip_shape = Some(Arc::clone(shape)),
        }
    }
}
