//! Parsed timing index used by the event selector for incremental rendering.

use ass_core::parser::{ast::EventType, Event};

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use crate::utils::EventTimes;

/// Parsed, start-sorted timing index for a script's events.
///
/// Its key is a hash of the events' types and times and of the comment-rendering
/// flag, so it is reused across frames and rebuilt only when one of them
/// changes. Each entry has an event's times and its original index, which preserves file-order rendering when active events are emitted.
#[derive(Debug, Clone)]
pub(super) struct TimeIndex {
    pub(super) key: u64,
    pub(super) by_start: Vec<(EventTimes, usize)>,
}

impl TimeIndex {
    /// Build the parsed time index for `events`.
    ///
    /// Each included event's start/end time string is parsed once here, and the
    /// resulting entries are sorted by start time so the selector can bound its
    /// per-frame scan with `partition_point`. `Dialogue` events are always
    /// included; `Comment` events only when `render_comments` is set.
    pub(super) fn build<'a>(
        events: impl Iterator<Item = &'a Event<'a>>,
        render_comments: bool,
        key: u64,
    ) -> Self {
        let mut by_start = Vec::new();
        for (idx, event) in events.enumerate() {
            let should_include = match event.event_type {
                EventType::Dialogue => true,
                EventType::Comment => render_comments,
                _ => false,
            };
            if should_include {
                by_start.push((EventTimes::of(event), idx));
            }
        }
        by_start.sort_unstable_by_key(|(times, _)| times.start);

        Self { key, by_start }
    }
}
