//! Parsing the tags inside a transform (`\t`).

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

use super::AnimatableTag;
use crate::pipeline::tag_processor::{parse_ass_alpha, parse_color};

/// The tags inside a `\t`, each as its name and its arguments. A name is
/// letters only, or a digit and letters (`1c`).
pub(in crate::pipeline) fn nested_tags(tags: &str) -> impl Iterator<Item = (&str, &str)> {
    tags.split('\\').skip(1).filter_map(|tag| {
        let letters = tag
            .strip_prefix(|c: char| c.is_ascii_digit())
            .unwrap_or(tag);
        let args = letters.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        let name = &tag[..tag.len() - args.len()];
        (!name.is_empty()).then_some((name, args))
    })
}

/// Parse tags that can be animated
pub(super) fn parse_animatable_tags(tags: &str) -> Vec<AnimatableTag> {
    nested_tags(tags)
        .filter_map(|(name, args)| create_animatable_tag(name, args))
        .collect()
}

fn create_animatable_tag(name: &str, args: &str) -> Option<AnimatableTag> {
    match name {
        "fs" => args.parse::<f32>().ok().map(AnimatableTag::FontSize),
        "fscx" => args.parse::<f32>().ok().map(AnimatableTag::FontScaleX),
        "fscy" => args.parse::<f32>().ok().map(AnimatableTag::FontScaleY),
        "fsp" => args.parse::<f32>().ok().map(AnimatableTag::FontSpacing),
        "frz" | "fr" => args.parse::<f32>().ok().map(AnimatableTag::FontRotationZ),
        "frx" => args.parse::<f32>().ok().map(AnimatableTag::FontRotationX),
        "fry" => args.parse::<f32>().ok().map(AnimatableTag::FontRotationY),
        "fax" => args.parse::<f32>().ok().map(AnimatableTag::ShearX),
        "fay" => args.parse::<f32>().ok().map(AnimatableTag::ShearY),
        "c" | "1c" => parse_color(args).map(AnimatableTag::PrimaryColor),
        "2c" => parse_color(args).map(AnimatableTag::SecondaryColor),
        "3c" => parse_color(args).map(AnimatableTag::OutlineColor),
        "4c" => parse_color(args).map(AnimatableTag::ShadowColor),
        "alpha" => parse_ass_alpha(args).map(AnimatableTag::Alpha),
        "1a" => parse_ass_alpha(args).map(AnimatableTag::PrimaryAlpha),
        "2a" => parse_ass_alpha(args).map(AnimatableTag::SecondaryAlpha),
        "3a" => parse_ass_alpha(args).map(AnimatableTag::OutlineAlpha),
        "4a" => parse_ass_alpha(args).map(AnimatableTag::ShadowAlpha),
        "bord" => args.parse::<f32>().ok().map(AnimatableTag::BorderWidth),
        "shad" => args.parse::<f32>().ok().map(AnimatableTag::ShadowDepth),
        "blur" => args.parse::<f32>().ok().map(AnimatableTag::Blur),
        "be" => args.parse::<f32>().ok().map(AnimatableTag::BlurEdges),
        _ => None,
    }
}
