//! A run's border and shadow: how big they are, their colours, and whether
//! the border is an outline or an opaque box.

use super::super::OwnedStyle;
use super::types::{RunCtx, TextDefaults};
use crate::pipeline::tag_processor::ProcessedTags;
use crate::renderer::RenderContext;

/// The border and shadow of one run, sized in frame pixels per axis.
pub(super) struct RunBorder {
    pub(super) outline_color: [u8; 4],
    pub(super) shadow_color: [u8; 4],
    /// Border width (`\bord`, `\xbord`, `\ybord`).
    pub(super) width: (f32, f32),
    /// Shadow offset (`\shad`, `\xshad`, `\yshad`).
    pub(super) shadow: (f32, f32),
    /// Whether the border is an opaque box behind the text (`BorderStyle: 3`)
    /// rather than an outline around it.
    pub(super) boxed: bool,
}

impl super::super::SoftwarePipeline {
    /// Resolve the border of a run with `tags` in `style`, in the given
    /// outline and shadow colours.
    ///
    /// Border and shadow sizes are script values scaled per axis by libass's
    /// border scale: frame/PlayRes with `ScaledBorderAndShadow`, frame/layout
    /// resolution without it.
    pub(super) fn run_border(
        &self,
        tags: &ProcessedTags,
        style: Option<&OwnedStyle>,
        defaults: &TextDefaults,
        ctx: &RunCtx,
        (outline_color, shadow_color): ([u8; 4], [u8; 4]),
    ) -> RunBorder {
        let scale = self.border_scale(ctx.context);
        let shadow = script_shadow(tags, defaults);
        RunBorder {
            outline_color,
            shadow_color,
            width: self.border_width(tags, defaults, ctx.context),
            shadow: (shadow.0 * scale.0, shadow.1 * scale.1),
            boxed: style
                .and_then(|s| s.border_style.trim().parse::<u8>().ok())
                .is_some_and(|border_style| border_style == 3),
        }
    }

    /// The border width of a run with `tags` per axis, in frame pixels.
    pub(super) fn border_width(
        &self,
        tags: &ProcessedTags,
        defaults: &TextDefaults,
        context: &RenderContext,
    ) -> (f32, f32) {
        let scale = self.border_scale(context);
        let border = script_border(tags, defaults);
        (border.0 * scale.0, border.1 * scale.1)
    }
}

/// The border width of a run with `tags` per axis, in script values.
pub(super) fn script_border(tags: &ProcessedTags, defaults: &TextDefaults) -> (f32, f32) {
    let format = &tags.formatting;
    let border = format.border.unwrap_or(defaults.outline);
    (
        format.border_x.unwrap_or(border),
        format.border_y.unwrap_or(border),
    )
}

/// The shadow offset of a run with `tags` per axis, in script values.
pub(super) fn script_shadow(tags: &ProcessedTags, defaults: &TextDefaults) -> (f32, f32) {
    let format = &tags.formatting;
    let shadow = format.shadow.unwrap_or(defaults.shadow);
    (
        format.shadow_x.unwrap_or(shadow),
        format.shadow_y.unwrap_or(shadow),
    )
}
