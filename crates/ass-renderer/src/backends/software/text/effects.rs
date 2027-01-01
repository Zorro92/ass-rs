//! A text run's effects, sorted by what the software backend does with them.

use std::sync::Arc;

use crate::backends::blur::shadow_place;
use crate::backends::coverage::clip::ClipRect;
use crate::pipeline::drawing::ClipShape;
use crate::pipeline::shaping::REGULAR;
use crate::pipeline::{Shear, TextData, TextEffect};

/// The widest blur that is drawn, in screen pixels. libass's `\blur100` only
/// passes it when the picture is ten times larger than the script's, and needs
/// gigabytes when it is hundreds of times larger.
const MAX_BLUR: f64 = 1024.0;

/// A straight RGBA colour.
pub(super) type Colour = [u8; 4];

/// The effects of one [`TextData`], each at most once.
pub(super) struct RunEffects {
    pub(super) weight: u16,
    pub(super) italic: bool,
    /// `\blur` radius across and down in screen pixels, 0 without one.
    pub(super) blur: (f64, f64),
    /// `\be` passes.
    pub(super) edge_blur: u32,
    /// Whether boxes take the place of the border.
    pub(super) boxed: bool,
    /// Border colour and its width along each axis in pixels of the frame.
    pub(super) border: Option<(Colour, f64, f64)>,
    /// Shadow colour and offset.
    pub(super) shadow: Option<(Colour, f64, f64)>,
    /// Whether the border and the shadow are drawn under the fill, too.
    pub(super) under_fill: (bool, bool),
    /// How much of the syllable is sung, and the colour of the rest. Without a
    /// sweep there is none once it is sung.
    pub(super) karaoke: Option<(f64, Colour)>,
    /// `\frx`, `\fry` and `\frz` in degrees.
    pub(super) rotation: [f64; 3],
    pub(super) shear: Shear,
    pub(super) clip: Option<ClipRect>,
    pub(super) clip_shape: Option<Arc<ClipShape>>,
    /// How many pixels the run is moved down once it is clipped.
    pub(super) shift: i32,
}

impl RunEffects {
    pub(super) fn of(data: &TextData) -> Self {
        Self {
            shift: data.shift,
            boxed: data.boxes.is_some(),
            under_fill: (data.border_under_fill, data.shadow_under_fill),
            ..Self::with(&data.effects)
        }
    }

    /// Where the shadow is from the run, in 64ths of a pixel.
    pub(super) fn shadow_place(&self) -> (i32, i32) {
        self.shadow.map_or((0, 0), |(_, x, y)| {
            (shadow_place(x, self.blur.0), shadow_place(y, self.blur.1))
        })
    }

    /// The effects of a run with these `effects`.
    pub(super) fn with(effects: &[TextEffect]) -> Self {
        let mut run = Self {
            weight: REGULAR,
            italic: false,
            blur: (0.0, 0.0),
            edge_blur: 0,
            boxed: false,
            border: None,
            shadow: None,
            under_fill: (true, true),
            karaoke: None,
            rotation: [0.0; 3],
            shear: Shear::default(),
            clip: None,
            clip_shape: None,
            shift: 0,
        };
        for effect in effects {
            run.set(effect);
        }
        run
    }

    /// Whether the glyphs have a border around them, not boxes behind them.
    pub(super) fn is_bordered(&self) -> bool {
        self.border.is_some() && !self.boxed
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
                style,
                secondary,
            } => {
                let is_left = progress < f64::INFINITY || matches!(style, 1 | 3);
                self.karaoke = is_left.then_some((progress, secondary));
            }
            TextEffect::Rotation { x, y, z } => self.rotation = [x, y, z],
            TextEffect::Shear(shear) => self.shear = shear,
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
