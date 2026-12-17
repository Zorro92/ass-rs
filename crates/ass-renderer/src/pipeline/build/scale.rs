//! Resolution scale factors for the software pipeline, as libass computes
//! them: positions and font sizes scale by frame ÷ `PlayRes`, `\blur` by
//! frame ÷ layout resolution, and border/shadow widths by one or the other
//! depending on `ScaledBorderAndShadow`.

use crate::renderer::RenderContext;

impl super::SoftwarePipeline {
    /// Frame size over `PlayRes` (libass `screen_scale`).
    pub(super) fn screen_scale(&self, context: &RenderContext) -> (f32, f32) {
        (
            context.width() as f32 / self.play_res_x,
            context.height() as f32 / self.play_res_y,
        )
    }

    /// Frame size over the layout resolution (libass `blur_scale`): the
    /// script's `LayoutRes` when set, else the context's storage size.
    pub(super) fn layout_scale(&self, context: &RenderContext) -> (f32, f32) {
        let (layout_x, layout_y) = self
            .layout_res
            .unwrap_or((context.storage_res_x(), context.storage_res_y()));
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
