//! Returning the last frame again while nothing on it changes.

use core::hash::{BuildHasher, Hash, Hasher};

use ahash::RandomState;
use ass_core::parser::{Event, Script, Section};

use super::{Frame, RenderContext};
use crate::pipeline::is_transition_effect;

/// The last frame drawn, if the events on it stand still: the common case of
/// a subtitle shown across many frames. A frame shares its pixels when it is
/// returned again.
#[derive(Default)]
pub(super) struct FrameCache {
    hasher: RandomState,
    last: Option<(u64, Frame)>,
}

impl FrameCache {
    /// The key of the frame that `events` of `script` make, or `None` when it
    /// changes with time.
    ///
    /// It is made from what the script says, not from where that is in
    /// memory: a script parsed anew is often at the address of the last one.
    pub(super) fn key(
        &self,
        script: &Script,
        events: &[&Event],
        context: &RenderContext,
    ) -> Option<u64> {
        if events.iter().any(|event| is_animated(event)) {
            return None;
        }
        let mut hasher = self.hasher.build_hasher();
        (context.width(), context.height()).hash(&mut hasher);
        (context.storage_res_x(), context.storage_res_y()).hash(&mut hasher);
        context.pixel_aspect_ratio().to_bits().hash(&mut hasher);
        for section in script.sections() {
            match section {
                Section::ScriptInfo(info) => info.hash(&mut hasher),
                Section::Styles(styles) => styles.hash(&mut hasher),
                Section::Fonts(fonts) => {
                    for font in fonts {
                        (font.filename, font.data_lines.len(), font.span).hash(&mut hasher);
                    }
                }
                Section::Events(_) | Section::Graphics(_) => {}
            }
        }
        events.hash(&mut hasher);
        Some(hasher.finish())
    }

    /// The last frame at `time_cs`, if it was stored with `key`.
    pub(super) fn get(&self, key: Option<u64>, time_cs: u32) -> Option<Frame> {
        let (last_key, frame) = self.last.as_ref()?;
        (key == Some(*last_key)).then(|| frame.with_timestamp(time_cs))
    }

    /// Keep `frame` if it has a `key`.
    pub(super) fn store(&mut self, key: Option<u64>, frame: &Frame) {
        self.last = key.map(|key| (key, frame.clone()));
    }
}

/// Whether an event looks different from one moment to the next: it has a
/// `\t`, `\move`, `\fad`, `\fade` or karaoke tag, or a `Banner` or `Scroll`
/// effect.
fn is_animated(event: &Event) -> bool {
    ["\\t", "\\move", "\\fad", "\\k", "\\K"]
        .iter()
        .any(|tag| event.text.contains(tag))
        || is_transition_effect(event.effect)
}
