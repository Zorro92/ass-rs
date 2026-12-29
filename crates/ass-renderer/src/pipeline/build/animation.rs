//! Transform (`\t`) animation application for the software pipeline.

use super::animation_final::set_final_value;
use crate::pipeline::{
    tag_processor::ProcessedTags,
    transform::{interpolate_color, interpolate_f32, AnimatableTag},
};

impl super::SoftwarePipeline {
    /// Apply transform animations to tags based on current time
    pub(super) fn apply_transform_animations(
        &self,
        tags: &mut ProcessedTags,
        event_start_cs: u32,
        event_end_cs: u32,
        current_time_cs: u32,
        default_colors: ([u8; 4], [u8; 4], [u8; 4], [u8; 4]), // primary, secondary, outline, shadow
        default_font_size: f32,
    ) {
        // Event duration in milliseconds: a \t with no explicit end animates over it.
        let alpha_defaults = [
            default_colors.0[3],
            default_colors.1[3],
            default_colors.2[3],
            default_colors.3[3],
        ];
        let full_duration_ms = event_end_cs
            .saturating_sub(event_start_cs)
            .saturating_mul(10);

        let transforms = core::mem::take(&mut tags.transforms);
        for transform_data in &transforms {
            let animation = &transform_data.animation;

            // Calculate time relative to event start (convert to milliseconds for animation)
            let relative_time_ms = if current_time_cs >= event_start_cs {
                (current_time_cs - event_start_cs) * 10 // Convert centiseconds to milliseconds
            } else {
                0
            };

            // Calculate animation progress (expects milliseconds)
            let progress = animation
                .timing
                .progress(relative_time_ms, full_duration_ms) as f32;

            // If animation hasn't started or has finished, we might not need to interpolate
            if progress <= 0.0 || progress >= 1.0 {
                if progress >= 1.0 {
                    // Apply final values
                    for target in &animation.target_tags {
                        set_final_value(tags, target, alpha_defaults);
                    }
                }
                // Don't return early - we still need to process the rest of the code
                // to apply effects like rotation
            } else if progress > 0.0 {
                // Interpolate values
                for target in &animation.target_tags {
                    match target {
                        AnimatableTag::FontSize(target_size) => {
                            if let Some(current) = tags.font.size {
                                tags.font.size =
                                    Some(interpolate_f32(current, *target_size, progress));
                            } else {
                                // No explicit \fs before \t: animate from the style's
                                // base size (libass), not from zero.
                                tags.font.size = Some(interpolate_f32(
                                    default_font_size,
                                    *target_size,
                                    progress,
                                ));
                            }
                        }
                        AnimatableTag::FontScaleX(target_scale) => {
                            let current = tags.font.scale_x.unwrap_or(100.0);
                            tags.font.scale_x =
                                Some(interpolate_f32(current, *target_scale, progress));
                        }
                        AnimatableTag::FontScaleY(target_scale) => {
                            let current = tags.font.scale_y.unwrap_or(100.0);
                            tags.font.scale_y =
                                Some(interpolate_f32(current, *target_scale, progress));
                        }
                        AnimatableTag::FontSpacing(target_spacing) => {
                            let current = tags.font.spacing.unwrap_or(0.0);
                            tags.font.spacing =
                                Some(interpolate_f32(current, *target_spacing, progress));
                        }
                        AnimatableTag::FontRotationZ(target_angle) => {
                            let current = tags.font.rotation_z.unwrap_or(0.0);
                            tags.font.rotation_z =
                                Some(interpolate_f32(current, *target_angle, progress));
                        }
                        AnimatableTag::FontRotationX(target_angle) => {
                            let current = tags.font.rotation_x.unwrap_or(0.0);
                            tags.font.rotation_x =
                                Some(interpolate_f32(current, *target_angle, progress));
                        }
                        AnimatableTag::FontRotationY(target_angle) => {
                            let current = tags.font.rotation_y.unwrap_or(0.0);
                            tags.font.rotation_y =
                                Some(interpolate_f32(current, *target_angle, progress));
                        }
                        AnimatableTag::ShearX(target) => {
                            let current = tags.shear_x.unwrap_or(0.0);
                            tags.shear_x = Some(interpolate_f32(current, *target, progress));
                        }
                        AnimatableTag::ShearY(target) => {
                            let current = tags.shear_y.unwrap_or(0.0);
                            tags.shear_y = Some(interpolate_f32(current, *target, progress));
                        }
                        AnimatableTag::PrimaryColor(target_color) => {
                            let current = tags.colors.primary.unwrap_or(default_colors.0);
                            tags.colors.primary =
                                Some(interpolate_color(current, *target_color, progress));
                        }
                        AnimatableTag::SecondaryColor(target_color) => {
                            let current = tags.colors.secondary.unwrap_or(default_colors.1);
                            tags.colors.secondary =
                                Some(interpolate_color(current, *target_color, progress));
                        }
                        AnimatableTag::OutlineColor(target_color) => {
                            let current = tags.colors.outline.unwrap_or(default_colors.2);
                            tags.colors.outline =
                                Some(interpolate_color(current, *target_color, progress));
                        }
                        AnimatableTag::ShadowColor(target_color) => {
                            let current = tags.colors.shadow.unwrap_or(default_colors.3);
                            tags.colors.shadow =
                                Some(interpolate_color(current, *target_color, progress));
                        }
                        alpha @ (AnimatableTag::Alpha(_)
                        | AnimatableTag::PrimaryAlpha(_)
                        | AnimatableTag::SecondaryAlpha(_)
                        | AnimatableTag::OutlineAlpha(_)
                        | AnimatableTag::ShadowAlpha(_)) => {
                            tags.colors.animate_alpha(alpha, progress, alpha_defaults)
                        }
                        AnimatableTag::BorderWidth(target_width) => {
                            let current = tags.formatting.border.unwrap_or(0.0);
                            tags.formatting.border =
                                Some(interpolate_f32(current, *target_width, progress));
                        }
                        AnimatableTag::ShadowDepth(target_depth) => {
                            let current = tags.formatting.shadow.unwrap_or(0.0);
                            tags.formatting.shadow =
                                Some(interpolate_f32(current, *target_depth, progress));
                        }
                        AnimatableTag::Blur(target_blur) => {
                            let current = tags.formatting.blur.unwrap_or(0.0);
                            tags.formatting.blur =
                                Some(interpolate_f32(current, *target_blur, progress));
                        }
                        AnimatableTag::BlurEdges(target_be) => {
                            let current = tags.formatting.blur_edges.unwrap_or(0.0);
                            tags.formatting.blur_edges =
                                Some(interpolate_f32(current, *target_be, progress));
                        }
                    }
                }
            }
        }
        tags.transforms = transforms;
    }
}
