//! Event margins, resolved the way libass resolves them.

use ass_core::parser::Event;

use super::style::OwnedStyle;
use crate::pipeline::script_res::parse_int_header;

/// Left, right and vertical margins of an event, in script (`PlayRes`) pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Margins {
    pub(super) left: i32,
    pub(super) right: i32,
    pub(super) vertical: i32,
}

impl Margins {
    /// Resolve the margins of `event` drawn in `style`. Both are read as
    /// libass reads integer fields, and each event field that reads as zero
    /// falls back to the style's field.
    pub(super) fn resolve(event: &Event, style: Option<&OwnedStyle>) -> Self {
        let pick =
            |event_field: &str, style_field: Option<&String>| match parse_int_header(event_field) {
                0 => style_field.map_or(0, |field| parse_int_header(field)),
                value => value,
            };
        Self {
            left: pick(event.margin_l, style.map(|s| &s.margin_l)),
            right: pick(event.margin_r, style.map(|s| &s.margin_r)),
            vertical: pick(event.margin_v, style.map(|s| &s.margin_v)),
        }
    }

    /// Horizontal anchor in script pixels for a numpad alignment. libass
    /// lays a line out in the band between the left and right margins: left
    /// columns start at the left margin, right columns end at the right one,
    /// and centre columns are centred in the band.
    pub(super) fn anchor_x(self, alignment: u8, play_res_x: f32) -> f32 {
        let left = self.left as f32;
        let right = play_res_x - self.right as f32;
        match alignment {
            1 | 4 | 7 => left,
            3 | 6 | 9 => right,
            _ => (left + right) / 2.0,
        }
    }

    /// Width of the band between the margins in script pixels, which libass
    /// wraps lines to.
    pub(super) fn band_width(self, play_res_x: f32) -> f32 {
        play_res_x - self.left as f32 - self.right as f32
    }
}

impl super::SoftwarePipeline {
    /// Margins of `event`, with its style looked up like the text path does
    /// (the default style when the event's style is unknown).
    pub(super) fn event_margins(&self, event: &Event) -> Margins {
        let style = self
            .styles_map
            .get(event.style)
            .or(self.default_style.as_ref());
        Margins::resolve(event, style)
    }
}
