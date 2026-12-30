//! Shared layout types for the software pipeline's text builder: style-derived
//! defaults and per-call context. Consumed by the
//! descendant `defaults`/`position`/`effects` modules and the orchestrator in
//! the parent module.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::super::{scale::Scales, transition::Transition};
use crate::pipeline::{drawing::ClipShape, tag_processor::ClipData};
use crate::renderer::RenderContext;

/// Style-derived defaults (font, size, colours, formatting) resolved once per
/// event. Borrows the run's resolved style for its zero-copy font name.
pub(in super::super) struct TextDefaults<'a> {
    pub(super) font_name: &'a str,
    /// The style's font size in script pixels, which can be below zero.
    pub(super) font_size_base: f64,
    /// Font weight of the style, 400 or 700 in most.
    pub(super) weight: u16,
    pub(super) italic: bool,
    pub(super) underline: bool,
    pub(super) strikeout: bool,
    pub(super) primary_color: [u8; 4],
    pub(super) secondary_color: [u8; 4],
    pub(super) outline_color: [u8; 4],
    pub(super) back_color: [u8; 4],
    /// Border width and shadow offset in script pixels, which are scaled per
    /// axis later (see `border_scale`).
    pub(super) outline: f64,
    pub(super) shadow: f64,
    pub(super) scale_x: f64,
    pub(super) scale_y: f64,
    pub(super) spacing: f64,
    pub(super) alignment: u8,
    /// The style's Angle: the `\frz` of runs that set none.
    pub(super) angle: f64,
    /// Whether the script asks for kerning.
    pub(super) kerning: bool,
    /// The two-letter code of the script's language, if it names one.
    pub(super) language: Option<[u8; 2]>,
}

/// Per-call rendering context shared by the per-segment helpers (constant
/// across every line and segment of the event).
pub(super) struct RunCtx<'a> {
    pub(super) context: &'a RenderContext,
    pub(super) scales: Scales,
    /// The event's `Banner`/`Scroll` effect at this moment, if any.
    pub(super) transition: Option<Transition>,
    /// The event's `\clip`/`\iclip` rectangle at this moment, if any.
    pub(super) clip: Option<ClipData>,
    /// The shape of the event's `\clip`/`\iclip` drawing, if any.
    pub(super) clip_shape: Option<Arc<ClipShape>>,
}
