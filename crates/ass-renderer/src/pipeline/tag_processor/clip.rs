//! `\clip` and `\iclip`: a rectangle, which a `\t` can move, or a drawing.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::parse::{parenthesized_args, parse_clip_args};
use super::types::{ClipData, ProcessedTags, TransformData};
use crate::pipeline::transform::{
    nested_tags, split_transform_args, TransformAnimation, TransformTiming,
};
use crate::utils::c_atoi;

/// A `\clip`/`\iclip` rectangle inside a `\t`.
#[derive(Debug, Clone)]
pub struct ClipAnimation {
    /// When the clipping region moves
    pub timing: TransformTiming,
    /// The rectangle it moves to
    pub target: ClipData,
}

impl ClipAnimation {
    /// Move `clip` as far as the animation is `now_ms` after the start of an
    /// event of `duration_ms`. As in libass, the corners are whole script
    /// pixels again afterwards, and the side to keep changes at any time.
    fn apply(&self, clip: &mut ClipData, now_ms: u32, duration_ms: u32) {
        let progress = self.timing.progress(now_ms, duration_ms);
        let step = |from: &mut f32, to: f32| {
            let moved = f64::from(*from) * (1.0 - progress) + f64::from(to) * progress;
            *from = moved as i32 as f32;
        };
        step(&mut clip.x1, self.target.x1);
        step(&mut clip.y1, self.target.y1);
        step(&mut clip.x2, self.target.x2);
        step(&mut clip.y2, self.target.y2);
        clip.inverse = self.target.inverse;
    }
}

/// The drawing of a `\clip`/`\iclip`, as written in the script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipDrawing {
    /// Drawing commands in the script's coordinates.
    pub commands: Arc<str>,
    /// Coordinates are divided by `2^(level - 1)`, as with `\pN`.
    pub level: i32,
    /// `\iclip`: keep what lies outside the shape instead.
    pub inverse: bool,
}

/// Parse a drawing `\clip`/`\iclip`: `(commands)` or `(level,commands)`.
/// `None` for any other number of arguments.
pub fn parse_clip_drawing(args: &str) -> Option<ClipDrawing> {
    let args = parenthesized_args(args);
    let (level, commands) = match args.as_slice() {
        [commands] => (1, *commands),
        [level, commands] => (c_atoi(level), *commands),
        _ => return None,
    };
    Some(ClipDrawing {
        commands: commands.into(),
        level,
        inverse: false,
    })
}

impl ProcessedTags {
    /// Apply a `\clip` (or `\iclip`, `inverse`) tag, one inside a `\t` with
    /// its `timing`. As in libass, the last rectangle and the first drawing
    /// count, and both clip together. A `\t` only moves rectangles.
    pub(crate) fn set_clip(&mut self, args: &str, inverse: bool, timing: Option<TransformTiming>) {
        if let Some(rectangle) = parse_clip_args(args) {
            let target = ClipData {
                inverse,
                ..rectangle
            };
            if let Some(timing) = timing {
                self.clip_animations.push(ClipAnimation { timing, target });
            } else {
                self.clip_animations.clear();
                self.clip = Some(target);
            }
        } else if self.clip_drawing.is_none() {
            self.clip_drawing =
                parse_clip_drawing(args).map(|drawing| ClipDrawing { inverse, ..drawing });
        }
    }

    /// Apply a `\t` tag. Its clips belong to the event, the other tags to the
    /// text after it.
    pub(crate) fn add_transform(&mut self, args: &str) {
        self.has_transform = true;
        let Some((timing, tags)) = split_transform_args(args) else {
            return;
        };
        for (name, args) in nested_tags(tags) {
            if matches!(name, "clip" | "iclip") {
                self.set_clip(args, name == "iclip", Some(timing));
            }
        }
        if let Some(animation) = TransformAnimation::parse(args) {
            self.transforms.push(TransformData { animation });
        }
    }

    /// The clipping region `now_ms` after the start of an event of
    /// `duration_ms`. It is the whole `frame` until a tag sets it.
    pub(crate) fn clip_at(
        &self,
        now_ms: u32,
        duration_ms: u32,
        frame: (f32, f32),
    ) -> Option<ClipData> {
        if self.clip.is_none() && self.clip_animations.is_empty() {
            return None;
        }
        let mut clip = self.clip.clone().unwrap_or(ClipData {
            x1: 0.0,
            y1: 0.0,
            x2: frame.0,
            y2: frame.1,
            inverse: false,
        });
        for animation in &self.clip_animations {
            animation.apply(&mut clip, now_ms, duration_ms);
        }
        Some(clip)
    }
}
