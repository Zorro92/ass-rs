//! Finding the events that are shown at a time without reading the times of all.

use ass_core::parser::{ast::EventType, Event};

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use crate::utils::{EventTimes, FrameTime};

/// The times of a script's events, read once.
#[derive(Debug, Clone)]
pub(super) struct TimeIndex {
    /// The events, first the one that starts first.
    by_start: Vec<Entry>,
}

#[derive(Debug, Clone)]
struct Entry {
    times: EventTimes,
    /// The same, but it ends when all the events before it are over, too.
    with_earlier: EventTimes,
    /// Where the event is in the script.
    index: usize,
}

impl TimeIndex {
    /// Read the times of `events`. `Comment` events are only among them with
    /// `render_comments`, and never others than those and `Dialogue`.
    pub(super) fn build<'a>(
        events: impl Iterator<Item = &'a Event<'a>>,
        render_comments: bool,
    ) -> Self {
        let is_shown = |event: &Event| match event.event_type {
            EventType::Dialogue => true,
            EventType::Comment => render_comments,
            _ => false,
        };
        let shown = events.enumerate().filter(|(_, event)| is_shown(event));
        let mut by_start: Vec<Entry> = shown
            .map(|(index, event)| {
                let times = EventTimes::of(event);
                Entry {
                    times,
                    with_earlier: times,
                    index,
                }
            })
            .collect();
        by_start.sort_unstable_by_key(|entry| entry.times.start);
        for next in 1..by_start.len() {
            let earlier = by_start[next - 1].with_earlier.end;
            let end = &mut by_start[next].with_earlier.end;
            *end = earlier.max(*end);
        }
        Self { by_start }
    }

    /// The indices of the events that are shown at `time`, in the order of the
    /// script.
    pub(super) fn shown_at(&self, time: FrameTime) -> Vec<usize> {
        let is_over = |entry: &Entry| entry.with_earlier.is_over(time);
        let first = self.by_start.partition_point(is_over);
        let started = |entry: &Entry| entry.times.has_started(time);
        let end = self.by_start.partition_point(started);
        let candidates = self.by_start.get(first..end).unwrap_or_default();
        let shown = candidates.iter().filter(|entry| entry.times.contain(time));
        let mut indices: Vec<usize> = shown.map(|entry| entry.index).collect();
        indices.sort_unstable();
        indices
    }
}
