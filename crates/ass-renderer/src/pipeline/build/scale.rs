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

    /// The size of the video that the script was made for: its `LayoutRes`
    /// when set, else the context's storage size (libass `ass_layout_res`).
    pub(super) fn layout_size(&self, context: &RenderContext) -> (u32, u32) {
        self.layout_res
            .unwrap_or((context.storage_res_x(), context.storage_res_y()))
    }

    /// The width of a pixel over its height: the context's when it has one and
    /// the script no `LayoutRes`, else the shape of the frame over that of the
    /// video.
    pub(super) fn pixel_aspect(&self, context: &RenderContext) -> f32 {
        let given = context.pixel_aspect_ratio();
        if given > 0.0 && given.is_finite() && self.layout_res.is_none() {
            return given;
        }
        let shape =
            |(width, height): (u32, u32)| f64::from(width.max(1)) / f64::from(height.max(1));
        let frame = shape((context.width(), context.height()));
        (frame / shape(self.layout_size(context))) as f32
    }

    /// Frame size over the layout resolution (libass `blur_scale`).
    pub(super) fn layout_scale(&self, context: &RenderContext) -> (f32, f32) {
        let (layout_x, layout_y) = self.layout_size(context);
        (
            context.width() as f32 / layout_x.max(1) as f32,
            context.height() as f32 / layout_y.max(1) as f32,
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
