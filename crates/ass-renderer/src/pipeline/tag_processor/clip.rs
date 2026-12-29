//! `\clip` and `\iclip`: a rectangle or a drawing.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::parse::{parenthesized_args, parse_clip_args};
use super::types::ProcessedTags;
use crate::utils::c_atoi;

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
    /// Apply a `\clip` (or `\iclip`, `inverse`) tag. As in libass, the last
    /// rectangle and the first drawing count, and both clip together.
    pub(crate) fn set_clip(&mut self, args: &str, inverse: bool) {
        if let Some(rectangle) = parse_clip_args(args) {
            self.clip = Some(super::ClipData {
                inverse,
                ..rectangle
            });
        } else if self.clip_drawing.is_none() {
            self.clip_drawing =
                parse_clip_drawing(args).map(|drawing| ClipDrawing { inverse, ..drawing });
        }
    }
}
