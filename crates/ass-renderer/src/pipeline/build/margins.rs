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
}
