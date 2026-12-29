//! Transform (`\t`) animation application for the software pipeline.

use crate::pipeline::{
    tag_processor::ProcessedTags,
    transform::{interpolate_color, interpolate_f32, AnimatableTag},
};

/// Apply the `\t` animations of `tags` as they stand at `time_cs` in an event
/// from `start_cs` to `end_cs`. Each one starts from the values it finds in
/// `tags`, so those a style gives must be filled in before.
pub(super) fn apply_transform_animations(
    tags: &mut ProcessedTags,
    start_cs: u32,
    end_cs: u32,
    time_cs: u32,
) {
    let duration_ms = end_cs.saturating_sub(start_cs).saturating_mul(10);
    let time_ms = time_cs.saturating_sub(start_cs).saturating_mul(10);
    let transforms = core::mem::take(&mut tags.transforms);
    for transform in &transforms {
        let animation = &transform.animation;
        let progress = animation.timing.progress(time_ms, duration_ms) as f32;
        if progress > 0.0 {
            for target in &animation.target_tags {
                animate(tags, target, progress.min(1.0));
            }
        }
    }
    tags.transforms = transforms;
}

/// Move the value `target` animates by `progress` (0 to 1) of the way.
fn animate(tags: &mut ProcessedTags, target: &AnimatableTag, progress: f32) {
    let done = progress >= 1.0;
    let number = |value: &mut Option<f32>, to: f32| {
        let from = value.unwrap_or(0.0);
        *value = Some(if done {
            to
        } else {
            interpolate_f32(from, to, progress)
        });
    };
    let color = |value: &mut Option<[u8; 4]>, to: [u8; 4]| {
        *value = Some(interpolate_color(value.unwrap_or(to), to, progress));
    };
    match target {
        AnimatableTag::FontSize(to) => number(&mut tags.font.size, *to),
        AnimatableTag::FontScaleX(to) => number(&mut tags.font.scale_x, *to),
        AnimatableTag::FontScaleY(to) => number(&mut tags.font.scale_y, *to),
        AnimatableTag::FontSpacing(to) => number(&mut tags.font.spacing, *to),
        AnimatableTag::FontRotationZ(to) => number(&mut tags.font.rotation_z, *to),
        AnimatableTag::FontRotationX(to) => number(&mut tags.font.rotation_x, *to),
        AnimatableTag::FontRotationY(to) => number(&mut tags.font.rotation_y, *to),
        AnimatableTag::ShearX(to) => number(&mut tags.shear_x, *to),
        AnimatableTag::ShearY(to) => number(&mut tags.shear_y, *to),
        AnimatableTag::PrimaryColor(to) => color(&mut tags.colors.primary, *to),
        AnimatableTag::SecondaryColor(to) => color(&mut tags.colors.secondary, *to),
        AnimatableTag::OutlineColor(to) => color(&mut tags.colors.outline, *to),
        AnimatableTag::ShadowColor(to) => color(&mut tags.colors.shadow, *to),
        AnimatableTag::Alpha(_)
        | AnimatableTag::PrimaryAlpha(_)
        | AnimatableTag::SecondaryAlpha(_)
        | AnimatableTag::OutlineAlpha(_)
        | AnimatableTag::ShadowAlpha(_) => tags.colors.animate_alpha(target, progress, [255; 4]),
        AnimatableTag::BorderWidth(to) => number(&mut tags.formatting.border, *to),
        AnimatableTag::ShadowDepth(to) => number(&mut tags.formatting.shadow, *to),
        AnimatableTag::Blur(to) => number(&mut tags.formatting.blur, *to),
        AnimatableTag::BlurEdges(to) => number(&mut tags.formatting.blur_edges, *to),
    }
}
