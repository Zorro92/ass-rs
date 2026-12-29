//! Per-run text effects for the software pipeline: formatting, outline/shadow/
//! blur, rotation, shear, scale and clip.

use super::border::RunBorder;
use super::clip::clip_effect;
use super::types::{RunCtx, TextDefaults};
use crate::pipeline::shaping::REGULAR;
use crate::pipeline::{tag_processor::ProcessedTags, TextData, TextEffect};

/// The distance between the camera of `\frx` and `\fry` and the text, in
/// pixels of the video (libass's 20000 64ths).
const CAMERA_DISTANCE: f32 = 20000.0 / 64.0;

impl super::super::SoftwarePipeline {
    /// Push the per-run effects (formatting, outline/shadow/blur, rotation,
    /// shear, scale, clip) onto `layer`.
    pub(super) fn push_text_effects(
        &self,
        layer: &mut TextData,
        tags: &ProcessedTags,
        border: &RunBorder,
        ctx: &RunCtx,
        defaults: &TextDefaults,
    ) {
        let default_scale_x = defaults.scale_x;
        let default_scale_y = defaults.scale_y;

        // Get formatting with inheritance from style
        let weight = tags.formatting.weight.unwrap_or(defaults.weight);
        let italic = tags.formatting.italic.unwrap_or(defaults.italic);
        let underline = tags.formatting.underline.unwrap_or(defaults.underline);
        let strikeout = tags.formatting.strikeout.unwrap_or(defaults.strikeout);

        // Add effects
        if weight != REGULAR {
            layer.effects.push(TextEffect::Weight(weight));
        }
        if italic {
            layer.effects.push(TextEffect::Italic);
        }
        if underline {
            layer.effects.push(TextEffect::Underline);
        }
        if strikeout {
            layer.effects.push(TextEffect::Strikethrough);
        }

        // A boxed run's border and shadow are layers of their own (see
        // `opaque_box`).
        if !border.boxed {
            push_border(layer, border);
        }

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
                radius: edge_blur_passes as f32,
            });
        }

        // Add rotation effects if present
        let rotation_x = tags.font.rotation_x.unwrap_or(0.0);
        let rotation_y = tags.font.rotation_y.unwrap_or(0.0);
        let rotation_z = tags.font.rotation_z.unwrap_or(0.0);
        if rotation_x != 0.0 || rotation_y != 0.0 || rotation_z != 0.0 {
            // As in VSFilter and libass, a run with a shadow turns about a
            // point that lies the shadow's offset up and to the left of the
            // event's centre. That centre is known once the event is laid out
            // (see `set_rotation_centre`).
            let (shadow_x, shadow_y) = border.shadow;
            layer.effects.push(TextEffect::Rotation {
                x: rotation_x,
                y: rotation_y,
                z: rotation_z,
                origin: Some((-shadow_x / ctx.scales.aspect, -shadow_y)),
                camera: CAMERA_DISTANCE * ctx.scales.layout.1,
            });
        }

        // Add shear effects if present
        let shear_x = tags.shear_x.unwrap_or(0.0);
        let shear_y = tags.shear_y.unwrap_or(0.0);
        if shear_x != 0.0 || shear_y != 0.0 {
            layer.effects.push(TextEffect::Shear {
                x: shear_x,
                y: shear_y,
            });
        }

        // Add a scale effect when either axis is non-100%. \fscy is folded
        // into the shaped font size (uniform), so the backend uses the
        // x/y ratio to correct the horizontal axis; \fscy alone (x=100,
        // y!=100) still needs the effect so that correction runs.
        let font_scale_x_val = tags.font.scale_x.unwrap_or(default_scale_x);
        let font_scale_y_val = tags.font.scale_y.unwrap_or(default_scale_y);
        if (font_scale_x_val - 100.0).abs() > 0.01 || (font_scale_y_val - 100.0).abs() > 0.01 {
            layer.effects.push(TextEffect::Scale {
                x: font_scale_x_val,
                y: font_scale_y_val,
            });
        }

        if let Some(clip) = clip_effect(ctx) {
            layer.effects.push(clip);
        }
        if let Some(shape) = &ctx.clip_shape {
            layer.effects.push(TextEffect::ClipDrawing(shape.clone()));
        }
    }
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
