//! Transform animation support for \t tags

mod parse;
mod timing;

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

pub(super) use parse::nested_tags;
use parse::parse_animatable_tags;
pub use timing::TransformTiming;

/// Transform animation data
#[derive(Debug, Clone)]
pub struct TransformAnimation {
    /// When the animation runs
    pub timing: TransformTiming,
    /// Tags to animate to
    pub target_tags: Vec<AnimatableTag>,
}

/// Tags that can be animated
#[derive(Debug, Clone)]
pub enum AnimatableTag {
    /// Font size
    FontSize(f32),
    /// Font scale X
    FontScaleX(f32),
    /// Font scale Y  
    FontScaleY(f32),
    /// Font spacing
    FontSpacing(f32),
    /// Font rotation Z
    FontRotationZ(f32),
    /// Font rotation X (3D)
    FontRotationX(f32),
    /// Font rotation Y (3D)
    FontRotationY(f32),
    /// Horizontal shear (`\fax`)
    ShearX(f32),
    /// Vertical shear (`\fay`)
    ShearY(f32),
    /// Primary color
    PrimaryColor([u8; 4]),
    /// Secondary color
    SecondaryColor([u8; 4]),
    /// Outline color
    OutlineColor([u8; 4]),
    /// Shadow color
    ShadowColor([u8; 4]),
    /// Alpha of all four colours (`\alpha`), as the ASS value (255
    /// transparent) before its low byte is taken
    Alpha(i32),
    /// Primary colour alpha (`\1a`)
    PrimaryAlpha(i32),
    /// Secondary colour alpha (`\2a`)
    SecondaryAlpha(i32),
    /// Outline colour alpha (`\3a`)
    OutlineAlpha(i32),
    /// Shadow colour alpha (`\4a`)
    ShadowAlpha(i32),
    /// Border width
    BorderWidth(f32),
    /// Shadow depth
    ShadowDepth(f32),
    /// Blur
    Blur(f32),
    /// Edge blur (`\be`); the animated value is rounded to a pass count
    /// when the effect is built
    BlurEdges(f32),
}

impl TransformAnimation {
    /// Parse the arguments of a `\t`: `(tags)`, `(accel,tags)`,
    /// `(start,end,tags)` or `(start,end,accel,tags)`. The closing
    /// parenthesis may be missing. `None` when there is nothing to animate.
    pub fn parse(args: &str) -> Option<Self> {
        let (timing, tags) = split_transform_args(args)?;
        let target_tags = parse_animatable_tags(tags);
        (!target_tags.is_empty()).then_some(Self {
            timing,
            target_tags,
        })
    }
}

/// Split the arguments of a `\t` into its timing and its tags. `None` when it
/// has no tags or too many numbers.
pub(super) fn split_transform_args(args: &str) -> Option<(TransformTiming, &str)> {
    let args = args.trim().strip_prefix('(')?;
    let args = args.strip_suffix(')').unwrap_or(args);
    // The tags are the last argument: they start after the last comma before
    // the first backslash.
    let numbers_end = args[..args.find('\\')?].rfind(',').unwrap_or(0);
    let (numbers, tags) = args.split_at(numbers_end);
    Some((TransformTiming::parse(numbers)?, tags))
}

/// Interpolate between two values based on progress
pub fn interpolate_f32(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}

/// Interpolate between two colors
pub fn interpolate_color(from: [u8; 4], to: [u8; 4], progress: f32) -> [u8; 4] {
    [
        (from[0] as f32 + (to[0] as f32 - from[0] as f32) * progress) as u8,
        (from[1] as f32 + (to[1] as f32 - from[1] as f32) * progress) as u8,
        (from[2] as f32 + (to[2] as f32 - from[2] as f32) * progress) as u8,
        (from[3] as f32 + (to[3] as f32 - from[3] as f32) * progress) as u8,
    ]
}

/// Interpolate an alpha as libass does: from an opacity (255 opaque) to an
/// ASS alpha of any size (255 transparent), in ASS alpha rounded towards
/// zero, keeping only the low byte of the result.
#[must_use]
pub fn interpolate_alpha(from: u8, to: i32, progress: f32) -> u8 {
    let progress = f64::from(progress);
    let value = (1.0 - progress) * f64::from(255 - from) + progress * f64::from(to);
    let in_range = value > f64::from(i32::MIN) && value < f64::from(i32::MAX) + 1.0;
    let ass_alpha = if in_range { value as i32 } else { i32::MIN };
    crate::pipeline::tag_processor::ass_alpha_to_opacity(ass_alpha)
}
