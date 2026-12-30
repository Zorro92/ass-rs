//! The fields of an event line, for the section parser and for single lines.

use super::event_text;
use crate::parser::ast::{Event, EventType, Span};
use alloc::vec::Vec;

/// The fields of an event when a script doesn't name them.
pub(super) const DEFAULT_FORMAT: [&str; 10] = [
    "Layer", "Start", "End", "Style", "Name", "MarginL", "MarginR", "MarginV", "Effect", "Text",
];

/// The type of the event on a `line` and its fields, which follow the colon.
pub(super) fn split_event_type(line: &str) -> Option<(EventType, &str)> {
    [
        ("Dialogue:", EventType::Dialogue),
        ("Comment:", EventType::Comment),
        ("Picture:", EventType::Picture),
        ("Sound:", EventType::Sound),
        ("Movie:", EventType::Movie),
        ("Command:", EventType::Command),
    ]
    .into_iter()
    .find_map(|(prefix, event_type)| Some((event_type, line.strip_prefix(prefix)?)))
}

/// An event line that ends before all fields of its format have a value.
pub(super) struct MissingFields {
    /// How many fields the format has.
    pub(super) expected: usize,
    /// How many of them the line has.
    pub(super) found: usize,
}

/// Read an event from its `data`, whose fields are named by `format`. The text
/// is always the rest of the line, so fields named after `Text` have no value.
/// `Actor` is another word for `Name`.
pub(super) fn read_event<'a>(
    event_type: EventType,
    data: &'a str,
    format: &[&str],
    span: Span,
) -> Result<Event<'a>, MissingFields> {
    let place = |name: &str| {
        format
            .iter()
            .position(|field| field.eq_ignore_ascii_case(name))
    };
    let text = place("Text");
    let format = text.map_or(format, |text| &format[..=text]);
    let limit = text.map_or(10, |text| text + 1);
    let mut parts = Vec::with_capacity(limit);
    parts.extend(data.splitn(limit, ','));
    if parts.len() < format.len() {
        return Err(MissingFields {
            expected: format.len(),
            found: parts.len(),
        });
    }

    let raw_field = |name: &str| place(name).and_then(|place| parts.get(place).copied());
    let get_field = |name: &str| raw_field(name).map_or("", str::trim);

    Ok(Event {
        event_type,
        layer: get_field("Layer"),
        start: get_field("Start"),
        end: get_field("End"),
        style: raw_field("Style").map_or("", str::trim_start),
        name: raw_field("Name").map_or_else(|| get_field("Actor"), str::trim),
        margin_l: get_field("MarginL"),
        margin_r: get_field("MarginR"),
        margin_v: get_field("MarginV"),
        margin_t: raw_field("MarginT").map(str::trim),
        margin_b: raw_field("MarginB").map(str::trim),
        effect: get_field("Effect"),
        text: raw_field("Text").map_or("", event_text),
        span,
    })
}
