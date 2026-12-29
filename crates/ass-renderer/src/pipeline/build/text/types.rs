//! Shared layout types for the software pipeline's text builder: style-derived
//! defaults, per-call and per-line context, and pen state. Consumed by the
//! descendant `defaults`/`position`/`effects` modules and the orchestrator in
//! the parent module.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use ass_core::parser::Event;

use super::super::transition::Transition;
use crate::pipeline::{drawing::ClipShape, tag_processor::ClipData};
use crate::renderer::RenderContext;

/// Style-derived defaults (font, size, colours, formatting) resolved once per
/// event. Borrows the run's resolved style for its zero-copy font name.
pub(in super::super) struct TextDefaults<'a> {
    pub(super) font_name: &'a str,
    pub(super) font_size_base: f32,
    /// Font weight: 400, or 700 for a bold style.
    pub(super) weight: u16,
    pub(super) italic: bool,
    pub(super) underline: bool,
    pub(super) strikeout: bool,
    pub(super) primary_color: [u8; 4],
    pub(super) secondary_color: [u8; 4],
    pub(super) outline_color: [u8; 4],
    pub(super) back_color: [u8; 4],
    pub(super) outline: f32,
    pub(super) shadow: f32,
    pub(super) scale_x: f32,
    pub(super) scale_y: f32,
    pub(super) spacing: f32,
    pub(super) alignment: u8,
    /// The style's Angle: the `\frz` of runs that set none.
    pub(super) angle: f32,
    /// Whether the script asks for kerning.
    pub(super) kerning: bool,
}

/// Per-call rendering context shared by the per-segment helpers (constant
/// across every line and segment of the event).
pub(super) struct RunCtx<'a, 'b> {
    pub(super) event: &'a Event<'b>,
    pub(super) context: &'a RenderContext,
    pub(super) time_cs: u32,
    pub(super) scale_x: f32,
    pub(super) scale_y: f32,
    /// The event's `Banner`/`Scroll` effect at this moment, if any.
    pub(super) transition: Option<Transition>,
    /// The event's `\clip`/`\iclip` rectangle at this moment, if any.
    pub(super) clip: Option<ClipData>,
    /// The shape of the event's `\clip`/`\iclip` drawing, if any.
    pub(super) clip_shape: Option<Arc<ClipShape>>,
}

/// Per-line layout constants consumed when positioning each segment.
pub(super) struct LineLayout {
    /// Width of the whole line, which aligns as one unit.
    pub(super) line_width: f32,
    /// Height of all the event's lines together.
    pub(super) block_height: f32,
    /// Width of the event's widest line.
    pub(super) block_width: f32,
    /// Distance from the top of the event's lines to the top of this line.
    pub(super) line_top: f32,
    /// Tallest ascent on this line: its baseline lies this far below its top.
    pub(super) line_ascent: f32,
}

/// Pen state carried across the segments of a single line.
pub(super) struct Pen {
    pub(super) current_x: f32,
    pub(super) needs_initial_position: bool,
}
