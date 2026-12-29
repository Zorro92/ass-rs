//! Parsing the tags inside a transform (`\t`).

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::String, vec::Vec};

use super::AnimatableTag;
use crate::pipeline::tag_processor::{parse_ass_alpha, parse_color};

/// Parse tags that can be animated
pub(super) fn parse_animatable_tags(tag_string: &str) -> Vec<AnimatableTag> {
    let mut tags = Vec::new();
    let mut pos = 0;
    let chars: Vec<char> = tag_string.chars().collect();

    while pos < chars.len() {
        if chars[pos] == '\\' {
            pos += 1;
            let tag_start = pos;

            // Parse tag name - stop at first non-letter character after initial letter(s)
            // unless it's a tag that starts with a digit (like 1c, 2c, 3a, 4a)
            let first_char = if tag_start < chars.len() {
                chars[tag_start]
            } else {
                ' '
            };
            if first_char.is_ascii_digit() {
                // Tags like 1c, 2c, 3a, 4a
                pos += 1; // Skip the digit
                while pos < chars.len() && chars[pos].is_ascii_alphabetic() {
                    pos += 1;
                }
            } else {
                // Normal tags - only letters
                while pos < chars.len() && chars[pos].is_ascii_alphabetic() {
                    pos += 1;
                }
            }

            if pos > tag_start {
                let tag_name = chars[tag_start..pos].iter().collect::<String>();

                // Parse tag arguments
                let arg_start = pos;
                while pos < chars.len() && chars[pos] != '\\' {
                    pos += 1;
                }

                let args = chars[arg_start..pos].iter().collect::<String>();

                // Create animatable tag
                if let Some(tag) = create_animatable_tag(&tag_name, &args) {
                    tags.push(tag);
                }
            }
        } else {
            pos += 1;
        }
    }

    tags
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
