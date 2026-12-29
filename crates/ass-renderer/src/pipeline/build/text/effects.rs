//! Per-run text effects for the software pipeline: formatting, outline/shadow/
//! blur/opaque-box, rotation, shear, scale and clip.

use super::super::transition::Transition;
use super::super::OwnedStyle;
use super::types::{EffectColors, RunCtx, TextDefaults};
use crate::pipeline::{tag_processor::ProcessedTags, TextData, TextEffect};

impl super::super::SoftwarePipeline {
    /// Push the per-run effects (formatting, outline/shadow/blur/opaque-box,
    /// rotation, shear, scale, clip) onto `layer`.
    pub(super) fn push_text_effects(
        &self,
        layer: &mut TextData,
        tags: &ProcessedTags,
        colors: EffectColors,
        ctx: &RunCtx,
        defaults: &TextDefaults,
        style: Option<&OwnedStyle>,
    ) {
        let scale_x = ctx.scale_x;
        let scale_y = ctx.scale_y;
        let default_outline = defaults.outline;
        let default_shadow = defaults.shadow;
        let default_scale_x = defaults.scale_x;
        let default_scale_y = defaults.scale_y;
        let outline_color = colors.outline_color;
        let shadow_color = colors.shadow_color;

        // Get formatting with inheritance from style
        let bold = tags.formatting.bold.unwrap_or(defaults.bold);
        let italic = tags.formatting.italic.unwrap_or(defaults.italic);
        let underline = tags.formatting.underline.unwrap_or(defaults.underline);
        let strikeout = tags.formatting.strikeout.unwrap_or(defaults.strikeout);

        // Add effects
        if bold {
            layer.effects.push(TextEffect::Bold);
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

        // Border and shadow widths are script values scaled per axis by
        // libass's border scale: frame/PlayRes with ScaledBorderAndShadow,
        // frame/layout resolution without it.
        let (border_scale_x, border_scale_y) = self.border_scale(ctx.context);
        let outline_width_x = tags
            .formatting
            .border_x
            .or(tags.formatting.border)
            .unwrap_or(default_outline)
            * border_scale_x;
        let outline_width_y = tags
            .formatting
            .border_y
            .or(tags.formatting.border)
            .unwrap_or(default_outline)
            * border_scale_y;
        let border_style = style
            .and_then(|s| s.border_style.trim().parse::<u8>().ok())
            .unwrap_or(1);
        if border_style == 3 {
            // BorderStyle 3: opaque box behind the text in the outline colour,
            // padded per-axis (\xbord/\ybord).
            layer.effects.push(TextEffect::OpaqueBox {
                color: outline_color,
                padding_x: outline_width_x,
                padding_y: outline_width_y,
            });
        } else if outline_width_x > 0.0 || outline_width_y > 0.0 {
            layer.effects.push(TextEffect::Outline {
                color: outline_color,
                width_x: outline_width_x,
                width_y: outline_width_y,
            });
        }

        let shadow_x = tags
            .formatting
            .shadow_x
            .or(tags.formatting.shadow)
            .unwrap_or(default_shadow)
            * border_scale_x;
        let shadow_y = tags
            .formatting
            .shadow_y
            .or(tags.formatting.shadow)
            .unwrap_or(default_shadow)
            * border_scale_y;
        if shadow_x != 0.0 || shadow_y != 0.0 {
            // libass offsets the shadow by the full (scaled) \shad distance.
            layer.effects.push(TextEffect::Shadow {
                color: shadow_color,
                x_offset: shadow_x,
                y_offset: shadow_y,
            });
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
            layer.effects.push(TextEffect::Blur {
                radius: blur_radius * self.layout_scale(ctx.context).1,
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
        let rotation_z = tags.font.rotation_z.or(tags.font.angle).unwrap_or(0.0);
        if rotation_x != 0.0 || rotation_y != 0.0 || rotation_z != 0.0 {
            // `\org` sets the rotation centre in script coordinates; scale
            // it to screen space for the backend.
            let origin = tags.origin.map(|(ox, oy)| (ox * scale_x, oy * scale_y));
            layer.effects.push(TextEffect::Rotation {
                x: rotation_x,
                y: rotation_y,
                z: rotation_z,
                origin,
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

        if let Some(clip) = clip_effect(tags, ctx) {
            layer.effects.push(clip);
        }
    }
}

/// The run's `\clip`/`\iclip` rectangle in screen pixels, cut on top and
/// bottom to a `Scroll` effect's band as libass cuts it (the band rounded
/// to whole pixels; the whole frame width when there is no `\clip`).
fn clip_effect(tags: &ProcessedTags, ctx: &RunCtx) -> Option<TextEffect> {
    let (scale_x, scale_y) = (ctx.scale_x, ctx.scale_y);
    let band = match ctx.transition {
        Some(Transition::Scroll { top, bottom, .. }) => {
            Some(((top * scale_y).round(), (bottom * scale_y).round()))
        }
        _ => None,
    };
    let clip = tags.clip.as_ref().map(|clip| TextEffect::Clip {
        x1: clip.x1 * scale_x,
        y1: clip.y1 * scale_y,
        x2: clip.x2 * scale_x,
        y2: clip.y2 * scale_y,
        inverse: clip.inverse,
    });
    match (clip, band) {
        (
            Some(TextEffect::Clip {
                x1,
                y1,
                x2,
                y2,
                inverse,
            }),
            Some((band_top, band_bottom)),
        ) => Some(TextEffect::Clip {
            x1,
            y1: y1.max(band_top),
            x2,
            y2: y2.min(band_bottom),
            inverse,
        }),
        (None, Some((band_top, band_bottom))) => Some(TextEffect::Clip {
            x1: 0.0,
            y1: band_top,
            x2: ctx.context.width() as f32,
            y2: band_bottom,
            inverse: false,
        }),
        (clip, _) => clip,
    }
}
