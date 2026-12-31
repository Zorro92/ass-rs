//! When an event is shown, read from its fields as libass reads them.

use ass_core::parser::Event;

use super::numbers::take_int;
use super::FrameTime;

/// When an event starts and ends, in milliseconds. It starts before the script
/// does if its time is negative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EventTimes {
    pub(crate) start: i64,
    pub(crate) end: i64,
}

/// How far an event is, in milliseconds, at most as many as tags can count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Moment {
    /// The time since the event's start.
    pub(crate) elapsed_ms: i32,
    /// How long the event is shown.
    pub(crate) duration_ms: i32,
}

impl EventTimes {
    /// The times of `event`.
    pub(crate) fn of(event: &Event) -> Self {
        Self {
            start: read_time(event.start) * 10,
            end: read_time(event.end) * 10,
        }
    }

    /// Whether the event is shown at `time`: from its start to right before its
    /// end.
    pub(crate) fn contain(self, time: FrameTime) -> bool {
        self.has_started(time) && !self.is_over(time)
    }

    /// Whether the event is shown at `time`, unless it is over by then.
    pub(crate) fn has_started(self, time: FrameTime) -> bool {
        self.start <= ms(time)
    }

    /// Whether the event has ended at `time`.
    pub(crate) fn is_over(self, time: FrameTime) -> bool {
        self.end <= ms(time)
    }

    /// How far the event is at `time`.
    pub(crate) fn at(self, time: FrameTime) -> Moment {
        Moment {
            elapsed_ms: self.ms_since_start(ms(time)),
            duration_ms: self.ms_since_start(self.end),
        }
    }

    fn ms_since_start(self, ms: i64) -> i32 {
        let elapsed = ms.saturating_sub(self.start).max(0);
        i32::try_from(elapsed).unwrap_or(i32::MAX)
    }
}

/// The milliseconds of `time`, to be compared with those of events.
fn ms(time: FrameTime) -> i64 {
    i64::try_from(time.as_ms()).unwrap_or(i64::MAX)
}

/// The centiseconds of `h:mm:ss.cc` as libass reads it (`string2timecode`,
/// with `sscanf`): each part is a whole number of any size, so `0:00:60.00` is
/// a minute and `.5` five centiseconds. A time without all four parts is 0.
fn read_time(text: &str) -> i64 {
    if let Some(time) = read_usual_time(text.as_bytes()) {
        return time;
    }
    let parts = || {
        let (hours, rest) = take_int(text)?;
        let (minutes, rest) = take_int(rest.strip_prefix(':')?)?;
        let (seconds, rest) = take_int(rest.strip_prefix(':')?)?;
        let (centiseconds, _) = take_int(rest.strip_prefix('.')?)?;
        Some([hours, minutes, seconds, centiseconds].map(i64::from))
    };
    parts().map_or(0, in_centiseconds)
}

/// The centiseconds of a time of the usual ten characters, in which each part
/// but the hour has two digits.
fn read_usual_time(text: &[u8]) -> Option<i64> {
    let &[h, b':', m1, m0, b':', s1, s0, b'.', c1, c0] = text else {
        return None;
    };
    let digits = [h, m1, m0, s1, s0, c1, c0];
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let [h, m1, m0, s1, s0, c1, c0] = digits.map(|digit| i64::from(digit - b'0'));
    let parts = [h, m1 * 10 + m0, s1 * 10 + s0, c1 * 10 + c0];
    Some(in_centiseconds(parts))
}

fn in_centiseconds([hours, minutes, seconds, centiseconds]: [i64; 4]) -> i64 {
    ((hours * 60 + minutes) * 60 + seconds) * 100 + centiseconds
}

#[cfg(test)]
mod tests {
    use super::{read_time, EventTimes, FrameTime, Moment};

    #[test]
    fn a_time_is_four_whole_numbers() {
        for (text, centiseconds) in [
            ("1:02:03.45", 372_345),
            ("0:00:60.00", 6_000),
            ("99:99:99.99", 36_243_999),
            ("9:87:65.43", 3_768_543),
            ("0:00:0-.05", 0),
            ("0:0-1:01.00", 0),
            ("0:01:+1.00", 6_100),
            (" 0: 0: 1. 5x", 105),
            ("+0:+0:+9.+0", 900),
            ("0:00:00.6000", 6_000),
            ("0:-1:69.00", 900),
            ("-0:00:03.00", 300),
            ("0:00:-3.00", -300),
            ("2147483647:0:0.0", 773_094_112_920_000),
        ] {
            assert_eq!(read_time(text), centiseconds, "{text}");
        }
    }

    #[test]
    fn a_time_with_a_part_missing_is_the_start() {
        for text in [
            "",
            "x",
            "0:00:09",
            "0:00:09.",
            "0:00:09.x",
            "0:00 :09.00",
            "9.00",
            "0:0:9:0",
        ] {
            assert_eq!(read_time(text), 0, "{text}");
        }
    }

    #[test]
    fn an_event_lasts_from_its_start_to_right_before_its_end() {
        let at = FrameTime::from_ms;
        let times = EventTimes {
            start: -50,
            end: 200,
        };
        assert_eq!(
            [0, 199, 200].map(|ms| times.contain(at(ms))),
            [true, true, false]
        );
        let moment = |elapsed_ms, duration_ms| Moment {
            elapsed_ms,
            duration_ms,
        };
        assert_eq!(times.at(at(3)), moment(53, 250));
        let late = EventTimes {
            start: 90,
            end: i64::MAX,
        };
        assert_eq!(late.at(at(89)), moment(0, i32::MAX));
        assert!(!late.has_started(at(89)) && !late.contain(at(u64::MAX)));
    }
}
