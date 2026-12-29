//! When an event is shown, read from its fields as libass reads them.

use ass_core::parser::Event;

use super::numbers::take_int;

/// When an event starts and ends, in centiseconds. It starts before the script
/// does if its time is negative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EventTimes {
    pub(crate) start: i64,
    pub(crate) end: i64,
}

impl EventTimes {
    /// The times of `event`.
    pub(crate) fn of(event: &Event) -> Self {
        Self {
            start: read_time(event.start),
            end: read_time(event.end),
        }
    }

    /// Whether the event is shown at `time_cs`: from its start to right before
    /// its end.
    pub(crate) fn contain(self, time_cs: u32) -> bool {
        (self.start..self.end).contains(&i64::from(time_cs))
    }

    /// Milliseconds from the event's start to `time_cs`, at most as many as
    /// tags can count.
    pub(crate) fn elapsed_ms(self, time_cs: u32) -> i32 {
        self.ms_since_start(i64::from(time_cs))
    }

    /// How long the event is shown, in milliseconds.
    pub(crate) fn duration_ms(self) -> i32 {
        self.ms_since_start(self.end)
    }

    fn ms_since_start(self, time_cs: i64) -> i32 {
        let ms = (time_cs - self.start).max(0) * 10;
        i32::try_from(ms).unwrap_or(i32::MAX)
    }
}

/// The centiseconds of `h:mm:ss.cc` as libass reads it (`string2timecode`,
/// with `sscanf`): each part is a whole number of any size, so `0:00:60.00` is
/// a minute and `.5` five centiseconds. A time without all four parts is 0.
fn read_time(text: &str) -> i64 {
    let parts = || {
        let (hours, rest) = take_int(text)?;
        let (minutes, rest) = take_int(rest.strip_prefix(':')?)?;
        let (seconds, rest) = take_int(rest.strip_prefix(':')?)?;
        let (centiseconds, _) = take_int(rest.strip_prefix('.')?)?;
        Some([hours, minutes, seconds, centiseconds].map(i64::from))
    };
    parts().map_or(0, |[hours, minutes, seconds, centiseconds]| {
        ((hours * 60 + minutes) * 60 + seconds) * 100 + centiseconds
    })
}

#[cfg(test)]
mod tests {
    use super::{read_time, EventTimes};

    #[test]
    fn a_time_is_four_whole_numbers() {
        for (text, centiseconds) in [
            ("1:02:03.45", 372_345),
            ("0:00:60.00", 6_000),
            ("99:99:99.99", 36_243_999),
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
        let times = EventTimes { start: -5, end: 20 };
        assert_eq!(
            [0, 19, 20].map(|time| times.contain(time)),
            [true, true, false]
        );
        assert_eq!((times.elapsed_ms(3), times.duration_ms()), (80, 250));
        let late = EventTimes {
            start: 9,
            end: i64::from(u32::MAX),
        };
        assert_eq!((late.elapsed_ms(3), late.duration_ms()), (0, i32::MAX));
    }
}
