//! Processed tag data structures used during rendering

use super::alignment::AlignmentTag;
use super::clip::ClipDrawing;
use super::karaoke::KaraokeData;
use super::{Boldness, Fade};
#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::String, vec::Vec};

/// Processed tag values ready for rendering
#[derive(Debug, Clone, Default)]
pub struct ProcessedTags {
    /// Position override (x, y)
    pub position: Option<(f64, f64)>,
    /// Move command (x1, y1, x2, y2, t1, t2), its times in milliseconds after
    /// the start of the event, both 0 for the whole event
    pub movement: Option<(f64, f64, f64, f64, i32, i32)>,
    /// Origin point for rotation (x, y)
    pub origin: Option<(f64, f64)>,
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
    /// The first `\fad` or `\fade`
    pub fade: Option<Fade>,
    /// Karaoke tags before the text
    pub karaoke: Option<KaraokeData>,
    /// Reset style
    pub reset: Option<String>,
    /// Baseline offset
    pub baseline_offset: Option<f64>,
    /// Perspective (\fax, \fay)
    pub shear_x: Option<f64>,
    pub shear_y: Option<f64>,
    /// Line breaks and special characters
    pub line_breaks: Vec<LineBreakType>,
    /// Non-breaking spaces positions
    pub nbsp_positions: Vec<usize>,
}

impl ProcessedTags {
    /// The memory that the tags take with the names in them, in bytes.
    pub(crate) fn size(&self) -> usize {
        let names = [&self.font.name, &self.reset].into_iter().flatten();
        size_of::<Self>() + names.map(String::len).sum::<usize>()
    }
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
    pub size: Option<f64>,
    /// `\fscx` as a fraction, 1 for 100 percent
    pub scale_x: Option<f64>,
    /// `\fscy` as a fraction, 1 for 100 percent
    pub scale_y: Option<f64>,
    pub spacing: Option<f64>,
    pub rotation_x: Option<f64>, // \frx
    pub rotation_y: Option<f64>, // \fry
    pub rotation_z: Option<f64>, // \frz
}

#[derive(Debug, Clone, Default)]
/// Text formatting override settings
pub struct FormattingOverrides {
    pub bold: Option<Boldness>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strikeout: Option<bool>,
    pub border_x: Option<f64>, // \xbord
    pub border_y: Option<f64>, // \ybord
    pub shadow_x: Option<f64>, // \xshad
    pub shadow_y: Option<f64>, // \yshad
    pub blur: Option<f64>,
    pub blur_edges: Option<f64>, // \be (edge blur)
    /// The first `\an` or `\a`
    pub alignment: Option<AlignmentTag>,
    pub margin_l: Option<f64>, // \q
    pub margin_r: Option<f64>,
    pub margin_v: Option<f64>,
    pub wrap_style: Option<u8>, // \q
    pub encoding: Option<i32>,  // \fe
}

#[derive(Debug, Clone)]
pub struct ClipData {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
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
