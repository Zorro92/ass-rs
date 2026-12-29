//! A run's border and shadow: how big they are, their colours, and whether
//! the border is an outline or an opaque box.

use super::super::OwnedStyle;
use super::types::{RunCtx, TextDefaults};
use crate::pipeline::tag_processor::ProcessedTags;
use crate::renderer::RenderContext;
use crate::utils::c_atoi;

/// The border and shadow of one run.
pub(super) struct RunBorder {
    pub(super) outline_color: [u8; 4],
    pub(super) shadow_color: [u8; 4],
    /// Border width (`\bord`, `\xbord`, `\ybord`) per axis in square pixels,
    /// as the border is stretched with the text.
    pub(super) width: (f32, f32),
    /// Shadow offset (`\shad`, `\xshad`, `\yshad`) per axis in frame pixels.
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
        let width = self.border_width(tags, defaults, ctx.context);
        RunBorder {
            outline_color,
            shadow_color,
            width: (width.0 / ctx.scales.aspect, width.1),
            shadow: (shadow.0 * scale.0, shadow.1 * scale.1),
            boxed: border_style(style) == 3,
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

/// The `BorderStyle` of `style`: 3 for opaque boxes, 4 for a box behind the
/// event, else an outline.
pub(super) fn border_style(style: Option<&OwnedStyle>) -> i32 {
    style.map_or(1, |style| c_atoi(&style.border_style))
}

/// The border width of a run with `tags` per axis, in script values.
pub(super) fn script_border(tags: &ProcessedTags, defaults: &TextDefaults) -> (f32, f32) {
    let format = &tags.formatting;
    (
        format.border_x.unwrap_or(defaults.outline),
        format.border_y.unwrap_or(defaults.outline),
    )
}

/// The shadow offset of a run with `tags` per axis, in script values.
pub(super) fn script_shadow(tags: &ProcessedTags, defaults: &TextDefaults) -> (f32, f32) {
    let format = &tags.formatting;
    (
        format.shadow_x.unwrap_or(defaults.shadow),
        format.shadow_y.unwrap_or(defaults.shadow),
    )
}
