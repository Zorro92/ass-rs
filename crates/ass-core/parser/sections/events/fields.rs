//! The fields of an event line, for the section parser and for single lines.

use super::event_text;
use crate::parser::ast::{Event, EventType, Span};
use alloc::{vec, vec::Vec};

/// The fields of an event when a script doesn't name them.
const DEFAULT_FORMAT: [&str; 10] = [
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

/// What a field of an event line is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    /// The number that says which events are drawn over others.
    Layer,
    /// When the event appears.
    Start,
    /// When the event disappears.
    End,
    /// The name of its style.
    Style,
    /// Who speaks.
    Name,
    /// The room on the left.
    MarginL,
    /// The room on the right.
    MarginR,
    /// The room above and below.
    MarginV,
    /// The room above.
    MarginT,
    /// The room below.
    MarginB,
    /// An effect that moves the event.
    Effect,
    /// What is shown.
    Text,
    /// Nothing that is known, or a second field for the same.
    Other,
}

/// The names of the columns. `Actor` is another word for `Name`, which comes first.
const COLUMN_NAMES: [(&str, Column); 13] = [
    ("Layer", Column::Layer),
    ("Start", Column::Start),
    ("End", Column::End),
    ("Style", Column::Style),
    ("Name", Column::Name),
    ("Actor", Column::Name),
    ("MarginL", Column::MarginL),
    ("MarginR", Column::MarginR),
    ("MarginV", Column::MarginV),
    ("MarginT", Column::MarginT),
    ("MarginB", Column::MarginB),
    ("Effect", Column::Effect),
    ("Text", Column::Text),
];

/// The most fields that a line of a format without a text has.
const MAX_FIELDS: usize = 10;

/// The fields of the event lines of a section. The text is always the rest of the
/// line, so fields named after `Text` have no value.
pub(super) struct EventFormat {
    /// What each field is for, up to the text.
    columns: Vec<Column>,
    /// How many fields a line has at most. The last one is the rest of it.
    limit: usize,
}

impl EventFormat {
    /// The format whose fields have these `names`, or the usual one.
    pub(super) fn of(names: Option<&[&str]>) -> Self {
        let names = names.unwrap_or(&DEFAULT_FORMAT);
        let place = |name: &str| {
            names
                .iter()
                .position(|field| field.eq_ignore_ascii_case(name))
        };
        let text = place("Text");
        let mut columns = vec![Column::Other; text.map_or(names.len(), |text| text + 1)];
        for (name, column) in COLUMN_NAMES {
            if !columns.contains(&column) {
                if let Some(place) = place(name).and_then(|place| columns.get_mut(place)) {
                    *place = column;
                }
            }
        }
        Self {
            columns,
            limit: text.map_or(MAX_FIELDS, |text| text + 1),
        }
    }

    /// Read an event from its `data`, the fields of its line.
    pub(super) fn read_event<'a>(
        &self,
        event_type: EventType,
        data: &'a str,
        span: Span,
    ) -> Result<Event<'a>, MissingFields> {
        let mut event = Event {
            event_type,
            layer: "",
            start: "",
            end: "",
            style: "",
            name: "",
            margin_l: "",
            margin_r: "",
            margin_v: "",
            margin_t: None,
            margin_b: None,
            effect: "",
            text: "",
            span,
        };
        let mut rest = Some(data);
        for (place, column) in self.columns.iter().enumerate() {
            let Some(line) = rest else {
                return Err(MissingFields {
                    expected: self.columns.len(),
                    found: place,
                });
            };
            let comma = if place + 1 < self.limit {
                line.bytes().position(|byte| byte == b',')
            } else {
                None
            };
            let value = &line[..comma.unwrap_or(line.len())];
            rest = comma.map(|comma| &line[comma + 1..]);
            match column {
                Column::Layer => event.layer = value.trim(),
                Column::Start => event.start = value.trim(),
                Column::End => event.end = value.trim(),
                Column::Style => event.style = value.trim_start(),
                Column::Name => event.name = value.trim(),
                Column::MarginL => event.margin_l = value.trim(),
                Column::MarginR => event.margin_r = value.trim(),
                Column::MarginV => event.margin_v = value.trim(),
                Column::MarginT => event.margin_t = Some(value.trim()),
                Column::MarginB => event.margin_b = Some(value.trim()),
                Column::Effect => event.effect = value.trim(),
                Column::Text => event.text = event_text(value),
                Column::Other => {}
            }
        }
        Ok(event)
    }
}
