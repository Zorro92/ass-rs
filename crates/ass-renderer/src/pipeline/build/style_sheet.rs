//! The styles of a script, and how its events and tags find them, as in libass
//! (`ass_lookup_style` and `lookup_style_strict`).

#[cfg(feature = "nostd")]
use alloc::{string::String, sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::String, sync::Arc, vec::Vec};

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
    built_in: Arc<OwnedStyle>,
}

/// One of the styles with the same name, of which the last one counts.
struct Entry {
    style: Arc<OwnedStyle>,
    /// Where in the script it is if there are events before it, else 0. Those
    /// events do not know it.
    known_from: usize,
}

impl Default for StyleSheet {
    fn default() -> Self {
        Self {
            named: AHashMap::new(),
            built_in: Arc::new(OwnedStyle::built_in()),
        }
    }
}

impl StyleSheet {
    pub(super) fn of_script(script: &Script) -> Self {
        let (source, ssa) = (Spans::new(script.source()), is_ssa_script(script));
        let mut sheet = Self::default();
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
                same_name.push(Entry {
                    style: Arc::new(style),
                    known_from,
                });
            }
        }
        sheet
    }

    /// The style of exactly this `name`, which is how `\r` looks for one.
    pub(super) fn named(&self, name: &str) -> Option<&Arc<OwnedStyle>> {
        let last = self.named.get(name).and_then(|entries| entries.last());
        last.map(|entry| &entry.style)
            .or_else(|| (name == DEFAULT).then_some(&self.built_in))
    }

    /// The style of `event`, one of those before it in the script. Stars before
    /// its name mean nothing, `Default` can be written in any case, and an
    /// unknown name stands for `Default` too. Without a field for a name, it has
    /// the built-in style.
    pub(super) fn of_event(&self, event: &Event) -> &Arc<OwnedStyle> {
        if lacks_style_field(event) {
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

/// Whether the line of `event` has no field for a style, not even an empty one.
/// Such a field is before the text, which is always the last one.
fn lacks_style_field(event: &Event) -> bool {
    let line_length = event.span.end.saturating_sub(event.span.start);
    let to_text = (event.text.as_ptr() as usize).checked_sub(event.style.as_ptr() as usize);
    event.style.is_empty() && to_text.is_none_or(|bytes| bytes > line_length)
}
