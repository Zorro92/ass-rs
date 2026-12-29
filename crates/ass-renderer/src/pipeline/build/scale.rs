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

/// The scales of an event.
#[derive(Clone, Copy)]
pub(super) struct Scales {
    /// Frame pixels per script pixel (libass `screen_scale`).
    pub(super) frame: (f32, f32),
    /// Square pixels per script pixel.
    pub(super) square: (f32, f32),
    /// Frame pixels per pixel of the video (libass `blur_scale`).
    pub(super) layout: (f32, f32),
    /// The width of a frame pixel over its height (libass `par_scale_x`).
    pub(super) aspect: f32,
}

impl super::SoftwarePipeline {
    /// The scales of the script in the frame of `context`.
    pub(super) fn scales(&self, context: &RenderContext) -> Scales {
        let frame = self.screen_scale(context);
        let aspect = self.pixel_aspect(context);
        Scales {
            frame,
            square: (frame.0 / aspect, frame.1),
            layout: self.layout_scale(context),
            aspect,
        }
    }

    /// Frame size over `PlayRes` (libass `screen_scale`).
    pub(super) fn screen_scale(&self, context: &RenderContext) -> (f32, f32) {
        (
            context.width() as f32 / self.play_res_x,
            context.height() as f32 / self.play_res_y,
        )
    }

    /// The size of the video that the script was made for (libass
    /// `ass_layout_res`): its `LayoutRes` when set, else the context's storage
    /// size. A video of unknown size is as large as the script's picture, and
    /// has the shape that the frame's pixels give it.
    pub(super) fn layout_size(&self, context: &RenderContext) -> (f32, f32) {
        let storage = (context.storage_res_x(), context.storage_res_y());
        let known = storage.0 > 0 && storage.1 > 0;
        if let Some((x, y)) = self.layout_res.or(known.then_some(storage)) {
            return (x as f32, y as f32);
        }
        let (x, y) = (self.play_res_x, self.play_res_y);
        let frame = frame_shape(context);
        match given_aspect(context) {
            Some(aspect) if aspect > 1.0 => ((y * frame / aspect).round().max(1.0), y),
            Some(aspect) if aspect < 1.0 => (x, (x / frame * aspect).round().max(1.0)),
            _ => (x, y),
        }
    }

    /// The width of a pixel over its height (libass `par_scale_x`): the shape
    /// of the frame over that of the video in a script with a `LayoutRes`,
    /// else the one given to the context, else the shape of the frame over
    /// that of the video if its size is known.
    pub(super) fn pixel_aspect(&self, context: &RenderContext) -> f32 {
        if self.layout_res.is_none() {
            if let Some(aspect) = given_aspect(context) {
                return aspect;
            }
            if context.storage_res_x() == 0 || context.storage_res_y() == 0 {
                return 1.0;
            }
        }
        let (x, y) = self.layout_size(context);
        frame_shape(context) / (x / y)
    }

    /// Frame size over the layout resolution (libass `blur_scale`).
    pub(super) fn layout_scale(&self, context: &RenderContext) -> (f32, f32) {
        let (layout_x, layout_y) = self.layout_size(context);
        (
            context.width() as f32 / layout_x,
            context.height() as f32 / layout_y,
        )
    }

    /// Scale for border and shadow widths (libass `border_scale`): the
    /// screen scale with `ScaledBorderAndShadow`, else the layout scale.
    pub(super) fn border_scale(&self, context: &RenderContext) -> (f32, f32) {
        if self.scaled_border_and_shadow {
            self.screen_scale(context)
        } else {
            self.layout_scale(context)
        }
    }
}

/// The pixel aspect ratio that the context was given, if any.
fn given_aspect(context: &RenderContext) -> Option<f32> {
    let aspect = context.pixel_aspect_ratio();
    (aspect > 0.0 && aspect.is_finite()).then_some(aspect)
}

/// The width of the frame over its height.
fn frame_shape(context: &RenderContext) -> f32 {
    context.width().max(1) as f32 / context.height().max(1) as f32
}
