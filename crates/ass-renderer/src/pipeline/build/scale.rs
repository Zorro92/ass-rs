//! Resolution scale factors for the software pipeline, as libass computes
//! them: positions and font sizes scale by frame ÷ `PlayRes`, `\blur` by
//! frame ÷ layout resolution, and border/shadow widths by one or the other
//! depending on `ScaledBorderAndShadow`.
//!
//! Text is laid out in square pixels. A frame whose pixels are not square, as
//! that of a video stretched to another shape, is as many of them wide as its
//! width over the pixel aspect ratio, and all text is stretched by that ratio
//! in the end.

use crate::renderer::RenderContext;

/// The scales of an event. They are kept in double precision, and places are
/// computed in the order that libass computes them in: a place or a length that
/// is halfway between two steps has to go to the same one.
#[derive(Clone, Copy)]
pub(super) struct Scales {
    /// Frame pixels per script pixel (libass `screen_scale`).
    pub(super) frame: (f64, f64),
    /// Frame pixels per pixel of the video (libass `blur_scale`).
    pub(super) layout: (f64, f64),
    /// Frame pixels per pixel of a border's width or a shadow's offset (libass
    /// `border_scale`).
    pub(super) border: (f64, f64),
    /// The width of a frame pixel over its height (libass `par_scale_x`).
    pub(super) aspect: f64,
    frame_size: (f64, f64),
    pub(super) play_res: (f64, f64),
}

impl Scales {
    /// The column `x` of the script in square pixels (libass `x2scr_pos`).
    pub(super) fn column(&self, x: f64) -> f64 {
        x * self.frame_size.0 / self.aspect / self.play_res.0
    }

    /// A `length` across in script pixels in square pixels.
    pub(super) fn across(&self, length: f64) -> f64 {
        length * self.frame.0 / self.aspect
    }

    /// A `length` down in script pixels in pixels.
    pub(super) fn down(&self, length: f64) -> f64 {
        length * self.frame.1
    }

    /// The row `y` of the script in pixels (libass `y2scr_pos`).
    pub(super) fn row(&self, y: f64) -> f64 {
        y * self.frame_size.1 / self.play_res.1
    }
}

impl super::SoftwarePipeline {
    /// The scales of the script in the frame of `context`.
    pub(super) fn scales(&self, context: &RenderContext) -> Scales {
        let frame_size = (f64::from(context.width()), f64::from(context.height()));
        let play_res = (f64::from(self.play_res_x), f64::from(self.play_res_y));
        let video = self.layout_size(context);
        let frame = (frame_size.0 / play_res.0, frame_size.1 / play_res.1);
        let layout = (frame_size.0 / video.0, frame_size.1 / video.1);
        let aspect = self.pixel_aspect(context);
        Scales {
            frame,
            layout,
            border: if self.scaled_border_and_shadow {
                frame
            } else {
                layout
            },
            aspect,
            frame_size,
            play_res,
        }
    }

    /// The size of the video that the script was made for (libass
    /// `ass_layout_res`): its `LayoutRes` when set, else the context's storage
    /// size. A video of unknown size is as large as the script's picture, and
    /// has the shape that the frame's pixels give it; as in libass, only the
    /// aspect ratio of the pixels is not a whole number there.
    pub(super) fn layout_size(&self, context: &RenderContext) -> (f64, f64) {
        let storage = (context.storage_res_x(), context.storage_res_y());
        let known = storage.0 > 0 && storage.1 > 0;
        if let Some((x, y)) = self.layout_res.or(known.then_some(storage)) {
            return (x.into(), y.into());
        }
        let (x, y) = (self.play_res_x, self.play_res_y);
        let (width, height) = (context.width().max(1), context.height().max(1));
        let side = |length: u32, across: u32, along: u32| {
            (u64::from(length) * u64::from(across) / u64::from(along)) as f64
        };
        match given_aspect(context) {
            Some(aspect) if aspect > 1.0 => {
                let x = side(y, width, height) / aspect;
                (x.round().max(1.0), y.into())
            }
            Some(aspect) if aspect < 1.0 => {
                let y = side(x, height, width) * aspect;
                (x.into(), y.round().max(1.0))
            }
            _ => (x.into(), y.into()),
        }
    }

    /// The width of a pixel over its height (libass `par_scale_x`): the shape
    /// of the frame over that of the video in a script with a `LayoutRes`,
    /// else the one given to the context, else the shape of the frame over
    /// that of the video if its size is known.
    fn pixel_aspect(&self, context: &RenderContext) -> f64 {
        if self.layout_res.is_none() {
            if let Some(aspect) = given_aspect(context) {
                return aspect;
            }
            if context.storage_res_x() == 0 || context.storage_res_y() == 0 {
                return 1.0;
            }
        }
        let (x, y) = self.layout_size(context);
        let frame = f64::from(context.width().max(1)) / f64::from(context.height().max(1));
        frame / (x / y)
    }
}

/// The pixel aspect ratio that the context was given, if any.
fn given_aspect(context: &RenderContext) -> Option<f64> {
    let aspect = f64::from(context.pixel_aspect_ratio());
    (aspect > 0.0 && aspect.is_finite()).then_some(aspect)
}
