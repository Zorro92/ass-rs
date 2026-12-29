//! `\clip` and `\iclip`: a rectangle, which a `\t` can move, or a drawing.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::types::{ClipData, ProcessedTags};
use crate::utils::{c_atoi, to_i32};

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

/// The drawing of a `\clip`/`\iclip` with the arguments `(commands)` or
/// `(level,commands)`. `None` for any other number of arguments.
fn clip_drawing(args: &[&str], inverse: bool) -> Option<ClipDrawing> {
    let (level, commands) = match args {
        [commands] => (1, *commands),
        [level, commands] => (c_atoi(level), *commands),
        _ => return None,
    };
    Some(ClipDrawing {
        commands: commands.into(),
        level,
        inverse,
    })
}

impl ProcessedTags {
    /// Apply a `\clip` (or `\iclip`, `inverse`) tag. A rectangle has four
    /// corners in whole script pixels. It moves the clipping region, at first
    /// the whole `frame`, `progress` of the way, but the side to keep changes
    /// at once. As in libass, the first drawing counts, together with the
    /// rectangle.
    pub(super) fn set_clip(
        &mut self,
        args: &[&str],
        inverse: bool,
        progress: f64,
        frame: (f32, f32),
    ) {
        let [x1, y1, x2, y2] = args else {
            if self.clip_drawing.is_none() {
                self.clip_drawing = clip_drawing(args, inverse);
            }
            return;
        };
        let clip = self.clip.get_or_insert(ClipData {
            x1: 0.0,
            y1: 0.0,
            x2: frame.0,
            y2: frame.1,
            inverse,
        });
        let step = |corner: &mut f32, to: &str| {
            let to = f64::from(c_atoi(to));
            *corner = to_i32(f64::from(*corner) * (1.0 - progress) + to * progress) as f32;
        };
        step(&mut clip.x1, x1);
        step(&mut clip.y1, y1);
        step(&mut clip.x2, x2);
        step(&mut clip.y2, y2);
        clip.inverse = inverse;
    }
}
