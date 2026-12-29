//! `\r`: reset the running override state the way libass does.

use crate::pipeline::tag_processor::ProcessedTags;

#[cfg(feature = "nostd")]
use alloc::string::ToString;
#[cfg(not(feature = "nostd"))]
use std::string::ToString;

/// Apply `\r` (empty `name`) or `\rName` to `current`.
///
/// libass resets every per-character property (colours, alpha, font, size,
/// weight, slant, decorations, border, shadow, scale, spacing, blur,
/// rotation, shear, running `\t` animations) to the event's style, or to the
/// style called `name`. Settings that apply to the whole event (`\pos`,
/// `\move`, `\org`, `\clip`, `\fad`, `\an`, `\q`, `\p`, `\pbo`) and karaoke
/// timing are kept. `name` is recorded in [`ProcessedTags::reset`] and
/// resolved against the script's styles when the event is built.
pub(super) fn reset_overrides(current: &mut ProcessedTags, name: &str) {
    let previous = core::mem::take(current);
    current.position = previous.position;
    current.movement = previous.movement;
    current.origin = previous.origin;
    current.clip = previous.clip;
    current.clip_animations = previous.clip_animations;
    current.clip_drawing = previous.clip_drawing;
    current.fade = previous.fade;
    current.drawing_mode = previous.drawing_mode;
    current.karaoke = previous.karaoke;
    current.baseline_offset = previous.baseline_offset;
    current.line_breaks = previous.line_breaks;
    current.nbsp_positions = previous.nbsp_positions;
    current.formatting.alignment = previous.formatting.alignment;
    current.formatting.wrap_style = previous.formatting.wrap_style;
    current.formatting.margin_l = previous.formatting.margin_l;
    current.formatting.margin_r = previous.formatting.margin_r;
    current.formatting.margin_v = previous.formatting.margin_v;
    current.reset = (!name.is_empty()).then(|| name.to_string());
}

/// Style name argument of a `\r` tag body (the text after `r`): libass takes
/// it up to an opening parenthesis and drops trailing spaces.
pub(super) fn style_name(args: &str) -> &str {
    args.split('(').next().unwrap_or_default().trim_end()
}
