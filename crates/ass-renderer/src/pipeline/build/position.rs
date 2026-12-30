//! The point of the script that an event is placed at.

use ass_core::parser::Event;

use crate::pipeline::tag_processor::ProcessedTags;
use crate::utils::{EventTimes, FrameTime};

/// Where the `\pos` or `\move` of an `event` with `tags` puts it at `time`, in
/// script pixels, if it has one.
pub(super) fn script_position(
    tags: &ProcessedTags,
    event: &Event,
    time: FrameTime,
) -> Option<(f64, f64)> {
    if tags.position.is_some() {
        return tags.position;
    }
    let (x1, y1, x2, y2, start, end) = tags.movement?;
    // The times count from the start of the event, and two zeros are all of it.
    let times = EventTimes::of(event);
    let (start, end) = if (start, end) == (0, 0) {
        (0.0, f64::from(times.duration_ms()))
    } else {
        (f64::from(start), f64::from(end))
    };
    let now = f64::from(times.elapsed_ms(time));
    let progress = if now <= start {
        0.0
    } else if now >= end {
        1.0
    } else {
        (now - start) / (end - start)
    };
    let along = |from: f64, to: f64| progress * (to - from) + from;
    Some((along(x1, x2), along(y1, y2)))
}
