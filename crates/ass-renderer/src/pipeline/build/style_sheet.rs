//! The styles of a script, and how its events and tags find them, as in libass
//! (`ass_lookup_style` and `lookup_style_strict`).

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::String, vec::Vec};

use ahash::AHashMap;
use ass_core::parser::{Event, Script, Section};
use ass_core::Spans;

use super::OwnedStyle;
use crate::pipeline::script_res::is_ssa_script;

/// The name of the style that stands in for unknown ones.
const DEFAULT: &str = "Default";

/// The styles of a script.
pub(super) struct StyleSheet {
    /// The styles with each name, in the order of the script.
    named: AHashMap<String, Vec<Entry>>,
    /// The style `Default` until the script has one.
    built_in: OwnedStyle,
    /// Whether the events have no field for a style, so all have the built-in
    /// one.
    unstyled: bool,
}

/// One of the styles with the same name, of which the last one counts.
struct Entry {
    style: OwnedStyle,
    /// Where in the script it is if there are events before it, else 0. Those
    /// events do not know it.
    known_from: usize,
}

impl Default for StyleSheet {
    fn default() -> Self {
        Self {
            named: AHashMap::new(),
            built_in: OwnedStyle::built_in(),
            unstyled: false,
        }
    }
}

impl StyleSheet {
    pub(super) fn of_script(script: &Script) -> Self {
        let (source, ssa) = (Spans::new(script.source()), is_ssa_script(script));
        let mut sheet = Self {
            unstyled: lacks_style_field(script),
            ..Self::default()
        };
        let mut after_events = false;
        for section in script.sections() {
            let styles = match section {
                Section::Styles(styles) => styles,
                Section::Events(events) => {
                    after_events |= !events.is_empty();
                    continue;
                }
                _ => continue,
            };
            for style in styles {
                let known_from = if after_events { style.span.start } else { 0 };
                let mut style = OwnedStyle::from_style(style, source, ssa);
                style.name = match style.name.trim_start_matches('*') {
                    "" => DEFAULT.into(),
                    name => name.into(),
                };
                let same_name = sheet.named.entry(style.name.clone()).or_default();
                same_name.push(Entry { style, known_from });
            }
        }
        sheet
    }

    /// The style of exactly this `name`, which is how `\r` looks for one.
    pub(super) fn named(&self, name: &str) -> Option<&OwnedStyle> {
        let last = self.named.get(name).and_then(|entries| entries.last());
        last.map(|entry| &entry.style)
            .or_else(|| (name == DEFAULT).then_some(&self.built_in))
    }

    /// The style of `event`, one of those before it in the script. Stars before
    /// its name mean nothing, `Default` can be written in any case, and an
    /// unknown name stands for `Default` too.
    pub(super) fn of_event(&self, event: &Event) -> &OwnedStyle {
        if self.unstyled {
            return &self.built_in;
        }
        let known = |name: &str| {
            let mut entries = self.named.get(name)?.iter().rev();
            entries.find(|entry| entry.known_from <= event.span.start)
        };
        let name = event.style.trim_start_matches('*');
        let own = (!name.eq_ignore_ascii_case(DEFAULT)).then(|| known(name));
        own.flatten()
            .or_else(|| known(DEFAULT))
            .map_or(&self.built_in, |entry| &entry.style)
    }
}

/// Whether the format of the events names no style before their text, which is
/// always the last field.
fn lacks_style_field(script: &Script) -> bool {
    script.events_format().is_some_and(|format| {
        !format
            .iter()
            .take_while(|field| !field.eq_ignore_ascii_case("Text"))
            .any(|field| field.eq_ignore_ascii_case("Style"))
    })
}
