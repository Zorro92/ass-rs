//! The end state of a `\t` animation: each animated tag set to its target.

use crate::pipeline::{tag_processor::ProcessedTags, transform::AnimatableTag};

/// Set the tag `target` animates to its final value in `tags`. Alphas start
/// from `alpha_defaults` (primary, secondary, outline, shadow) when unset.
pub(super) fn set_final_value(
    tags: &mut ProcessedTags,
    target: &AnimatableTag,
    alpha_defaults: [u8; 4],
) {
    match target {
        AnimatableTag::FontSize(size) => tags.font.size = Some(*size),
        AnimatableTag::FontScaleX(scale) => tags.font.scale_x = Some(*scale),
        AnimatableTag::FontScaleY(scale) => tags.font.scale_y = Some(*scale),
        AnimatableTag::FontSpacing(spacing) => tags.font.spacing = Some(*spacing),
        AnimatableTag::FontRotationZ(angle) => tags.font.rotation_z = Some(*angle),
        AnimatableTag::FontRotationX(angle) => tags.font.rotation_x = Some(*angle),
        AnimatableTag::FontRotationY(angle) => tags.font.rotation_y = Some(*angle),
        AnimatableTag::ShearX(shear) => tags.shear_x = Some(*shear),
        AnimatableTag::ShearY(shear) => tags.shear_y = Some(*shear),
        AnimatableTag::PrimaryColor(color) => tags.colors.primary = Some(*color),
        AnimatableTag::SecondaryColor(color) => tags.colors.secondary = Some(*color),
        AnimatableTag::OutlineColor(color) => tags.colors.outline = Some(*color),
        AnimatableTag::ShadowColor(color) => tags.colors.shadow = Some(*color),
        alpha @ (AnimatableTag::Alpha(_)
        | AnimatableTag::PrimaryAlpha(_)
        | AnimatableTag::SecondaryAlpha(_)
        | AnimatableTag::OutlineAlpha(_)
        | AnimatableTag::ShadowAlpha(_)) => tags.colors.animate_alpha(alpha, 1.0, alpha_defaults),
        AnimatableTag::BorderWidth(width) => tags.formatting.border = Some(*width),
        AnimatableTag::ShadowDepth(depth) => tags.formatting.shadow = Some(*depth),
        AnimatableTag::Blur(blur) => tags.formatting.blur = Some(*blur),
        AnimatableTag::BlurEdges(be) => tags.formatting.blur_edges = Some(*be),
    }
}
