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
    pub(super) fn resolve(event: &Event, style: &OwnedStyle) -> Self {
        let pick = |event_field: &str, style_field: &str| match parse_int_header(event_field) {
            0 => parse_int_header(style_field),
            value => value,
        };
        Self {
            left: pick(event.margin_l, &style.margin_l),
            right: pick(event.margin_r, &style.margin_r),
            vertical: pick(event.margin_v, &style.margin_v),
        }
    }
}
