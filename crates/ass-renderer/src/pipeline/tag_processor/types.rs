//! Processed tag data structures used during rendering

use super::clip::ClipDrawing;
use super::karaoke::KaraokeData;
#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::String, vec::Vec};

/// Processed tag values ready for rendering
#[derive(Debug, Clone, Default)]
pub struct ProcessedTags {
    /// Position override (x, y)
    pub position: Option<(f32, f32)>,
    /// Move command (x1, y1, x2, y2, t1, t2), its times in milliseconds after
    /// the start of the event, both 0 for the whole event
    pub movement: Option<(f32, f32, f32, f32, i32, i32)>,
    /// Origin point for rotation (x, y)
    pub origin: Option<(f32, f32)>,
    /// Color overrides (primary, secondary, outline, shadow)
    pub colors: ColorOverrides,
    /// Font overrides
    pub font: FontOverrides,
    /// Text formatting overrides
    pub formatting: FormattingOverrides,
    /// Whether the event has a `\t`, even one that animates nothing
    pub has_transform: bool,
    /// Drawing mode level
    pub drawing_mode: Option<u8>,
    /// Clipping region
    pub clip: Option<ClipData>,
    /// Clipping shape, which applies together with `clip`
    pub clip_drawing: Option<ClipDrawing>,
    /// ASS alpha (0 opaque) of a `\fad` or `\fade` at the moment
    pub fade: Option<i32>,
    /// Karaoke tags before the text
    pub karaoke: Option<KaraokeData>,
    /// Reset style
    pub reset: Option<String>,
    /// Baseline offset
    pub baseline_offset: Option<f32>,
    /// Perspective (\fax, \fay)
    pub shear_x: Option<f32>,
    pub shear_y: Option<f32>,
    /// Line breaks and special characters
    pub line_breaks: Vec<LineBreakType>,
    /// Non-breaking spaces positions
    pub nbsp_positions: Vec<usize>,
}

#[derive(Debug, Clone, Default)]
/// Color override settings for rendering
pub struct ColorOverrides {
    /// Primary color override
    pub primary: Option<[u8; 4]>,
    /// Secondary color override
    pub secondary: Option<[u8; 4]>,
    /// Outline color override
    pub outline: Option<[u8; 4]>,
    /// Shadow color override
    pub shadow: Option<[u8; 4]>,
    /// Primary color alpha override (`\1a`, or `\alpha` when it came later)
    pub alpha1: Option<u8>,
    /// Secondary color alpha override (\2a)
    pub alpha2: Option<u8>,
    /// Outline color alpha override (\3a)
    pub alpha3: Option<u8>,
    /// Shadow color alpha override (\4a)
    pub alpha4: Option<u8>,
}

#[derive(Debug, Clone, Default)]
/// Font override settings
pub struct FontOverrides {
    pub name: Option<String>,
    pub size: Option<f32>,
    pub scale_x: Option<f32>,
    pub scale_y: Option<f32>,
    pub spacing: Option<f32>,
    pub rotation_x: Option<f32>, // \frx
    pub rotation_y: Option<f32>, // \fry
    pub rotation_z: Option<f32>, // \frz
}

#[derive(Debug, Clone, Default)]
/// Text formatting override settings
pub struct FormattingOverrides {
    /// Font weight: 400 for `\b0`, 700 for `\b1`
    pub weight: Option<u16>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strikeout: Option<bool>,
    pub border_x: Option<f32>, // \xbord
    pub border_y: Option<f32>, // \ybord
    pub shadow_x: Option<f32>, // \xshad
    pub shadow_y: Option<f32>, // \yshad
    pub blur: Option<f32>,
    pub blur_edges: Option<f32>, // \be (edge blur)
    pub alignment: Option<u8>,
    /// Whether an `\an` or `\a` was read, even one with an invalid value
    pub alignment_read: bool,
    pub margin_l: Option<f32>, // \q
    pub margin_r: Option<f32>,
    pub margin_v: Option<f32>,
    pub wrap_style: Option<u8>, // \q
}

#[derive(Debug, Clone)]
pub struct ClipData {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub inverse: bool,
}

#[derive(Debug, Clone)]
/// Line break types in ASS text
pub enum LineBreakType {
    /// Hard line break (\N) at position in text
    Hard(usize),
    /// Soft line break (\n) at position in text
    Soft(usize),
}
