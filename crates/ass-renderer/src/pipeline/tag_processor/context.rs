//! What the tags of an event are read against: the time, the script's
//! settings and the values of its styles.

/// The values of a style that tags start from when they change one step by
/// step, in script units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StyleValues {
    /// Font size
    pub font_size: f64,
    /// Horizontal and vertical scale, 1 for 100 percent
    pub scale: (f64, f64),
    /// Letter spacing
    pub spacing: f64,
    /// Rotation in degrees
    pub angle: f64,
    /// Border width
    pub border: f64,
    /// Shadow depth
    pub shadow: f64,
    /// Primary, secondary, outline and shadow colour, with their opacity
    pub colors: [[u8; 4]; 4],
}

impl Default for StyleValues {
    fn default() -> Self {
        Self {
            font_size: 48.0,
            scale: (1.0, 1.0),
            spacing: 0.0,
            angle: 0.0,
            border: 2.0,
            shadow: 2.0,
            colors: [[255; 4], [255, 0, 0, 255], [0, 0, 0, 255], [0, 0, 0, 128]],
        }
    }
}

/// The event whose tags are read and the script it belongs to.
#[derive(Clone, Copy)]
pub struct TagContext<'a> {
    /// Time since the start of the event in milliseconds, which only `\t` asks
    /// for
    pub now_ms: i32,
    /// Length of the event in milliseconds
    pub duration_ms: i32,
    /// The script's `WrapStyle`
    pub wrap_style: u8,
    /// `PlayResX` and `PlayResY`: the clipping region until a tag sets it
    pub play_res: (f64, f64),
    /// The style of the event
    pub style: StyleValues,
    /// The style with a name, which `\r` can ask for
    pub named_style: &'a dyn Fn(&str) -> Option<StyleValues>,
}

impl Default for TagContext<'_> {
    fn default() -> Self {
        Self {
            now_ms: 0,
            duration_ms: 0,
            wrap_style: 0,
            play_res: (384.0, 288.0),
            style: StyleValues::default(),
            named_style: &|_| None,
        }
    }
}
