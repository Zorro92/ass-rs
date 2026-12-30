//! Per-run text effects for the software pipeline: formatting, outline/shadow/
//! blur, rotation, shear and clip.

use super::border::RunBorder;
use super::clip::clip_effect;
use super::types::{RunCtx, TextDefaults};
use crate::pipeline::shaping::REGULAR;
use crate::pipeline::{tag_processor::ProcessedTags, Shear, TextData, TextEffect};

impl super::super::SoftwarePipeline {
    /// Push the per-run effects (formatting, outline/shadow/blur, rotation,
    /// shear, clip) onto `layer`.
    pub(super) fn push_text_effects(
        &self,
        layer: &mut TextData,
        tags: &ProcessedTags,
        border: &RunBorder,
        ctx: &RunCtx,
        defaults: &TextDefaults,
    ) {
        if layer.drawing.is_none() {
            push_formatting(layer, tags, defaults);
        }

        push_border(layer, border);

        // Add blur effect - handle both blur and edge blur
        let blur_radius = tags.formatting.blur.unwrap_or(0.0);
        let edge_blur = tags.formatting.blur_edges.unwrap_or(0.0);
        if blur_radius > 0.0 {
            // libass converts \blur to screen pixels via blur_scale =
            // frame/layout resolution (LayoutRes, else the storage size),
            // independent of ScaledBorderAndShadow; apply_gaussian_blur then
            // maps that screen radius to a Gaussian std-dev with
            // blur_radius_scale = 2/sqrt(ln 256).
            let scale = ctx.scales.layout;
            layer.effects.push(TextEffect::Blur {
                radius_x: blur_radius * scale.0,
                radius_y: blur_radius * scale.1,
            });
        }
        let edge_blur_passes = crate::pipeline::edge_blur::passes(edge_blur);
        if edge_blur_passes > 0 {
            layer.effects.push(TextEffect::EdgeBlur {
                radius: edge_blur_passes.into(),
            });
        }

        // Add rotation effects if present
        let rotation_x = tags.font.rotation_x.unwrap_or(0.0);
        let rotation_y = tags.font.rotation_y.unwrap_or(0.0);
        let rotation_z = tags.font.rotation_z.unwrap_or(0.0);
        if rotation_x != 0.0 || rotation_y != 0.0 || rotation_z != 0.0 {
            layer.effects.push(TextEffect::Rotation {
                x: rotation_x,
                y: rotation_y,
                z: rotation_z,
            });
        }

        let shear_x = tags.shear_x.unwrap_or(0.0);
        let shear_y = tags.shear_y.unwrap_or(0.0);
        if shear_x != 0.0 || shear_y != 0.0 {
            // Text has `\fscx` and `\fscy` in the size of its font.
            let scale = match layer.drawing {
                None => (layer.font_size.across, layer.font_size.down),
                Some(_) => (
                    tags.font.scale_x.unwrap_or(defaults.scale_x) / 100.0,
                    tags.font.scale_y.unwrap_or(defaults.scale_y) / 100.0,
                ),
            };
            layer.effects.push(TextEffect::Shear(Shear {
                x: shear_x,
                y: shear_y,
                scale,
            }));
        }

        if let Some(clip) = clip_effect(ctx) {
            layer.effects.push(clip);
        }
        if let Some(shape) = &ctx.clip_shape {
            layer.effects.push(TextEffect::ClipDrawing(shape.clone()));
        }
    }
}

/// Push the weight, slant and lines of a text run, those it has.
fn push_formatting(layer: &mut TextData, tags: &ProcessedTags, defaults: &TextDefaults) {
    let format = &tags.formatting;
    let weight = format.bold.unwrap_or(defaults.bold).weight();
    if weight != REGULAR {
        layer.effects.push(TextEffect::Weight(weight));
    }
    let flags = [
        (format.italic, defaults.italic, TextEffect::Italic),
        (format.underline, defaults.underline, TextEffect::Underline),
        (
            format.strikeout,
            defaults.strikeout,
            TextEffect::Strikethrough,
        ),
    ];
    let set = flags
        .into_iter()
        .filter(|(tag, style, _)| tag.unwrap_or(*style));
    layer.effects.extend(set.map(|(_, _, effect)| effect));
}

/// Push the outline and shadow of a run, those it has.
fn push_border(layer: &mut TextData, border: &RunBorder) {
    let (width_x, width_y) = border.width;
    if width_x > 0.0 || width_y > 0.0 {
        layer.effects.push(TextEffect::Outline {
            color: border.outline_color,
            width_x,
            width_y,
        });
    }
    let (x_offset, y_offset) = border.shadow;
    if x_offset != 0.0 || y_offset != 0.0 {
        layer.effects.push(TextEffect::Shadow {
            color: border.shadow_color,
            x_offset,
            y_offset,
        });
    }
}
