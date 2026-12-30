//! The time a frame is shown at.

use core::time::Duration;

/// A moment of a script, in whole milliseconds from its start, as libass
/// counts them.
///
/// It is made from a [`Duration`], or from a number of centiseconds, the unit
/// of the times in a script. Video frames are rarely shown at whole
/// centiseconds, so a player should give their times as a `Duration`:
///
/// ```
/// use ass_renderer::FrameTime;
/// use std::time::Duration;
///
/// let second_frame = FrameTime::from(Duration::from_secs_f64(1001.0 / 24000.0));
/// assert_eq!(second_frame, FrameTime::from_ms(41));
/// assert_eq!(FrameTime::from(150), FrameTime::from_ms(1500));
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FrameTime(u64);

impl FrameTime {
    /// The moment `ms` milliseconds after the start.
    #[must_use]
    pub const fn from_ms(ms: u64) -> Self {
        Self(ms)
    }

    /// Milliseconds since the start.
    #[must_use]
    pub const fn as_ms(self) -> u64 {
        self.0
    }

    /// Whole centiseconds since the start, at most as many as fit.
    #[must_use]
    pub fn as_cs(self) -> u32 {
        u32::try_from(self.0 / 10).unwrap_or(u32::MAX)
    }
}

impl From<u32> for FrameTime {
    /// The moment `cs` centiseconds after the start.
    fn from(cs: u32) -> Self {
        Self(u64::from(cs) * 10)
    }
}

impl From<Duration> for FrameTime {
    /// The last whole millisecond of `since_start`.
    fn from(since_start: Duration) -> Self {
        Self(u64::try_from(since_start.as_millis()).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, FrameTime};

    #[test]
    fn numbers_are_centiseconds() {
        assert_eq!(FrameTime::from(104).as_ms(), 1040);
        assert_eq!(FrameTime::from(u32::MAX).as_cs(), u32::MAX);
        assert_eq!(FrameTime::from_ms(1049).as_cs(), 104);
    }

    #[test]
    fn long_times_stop_at_the_last_that_fits() {
        assert_eq!(FrameTime::from(Duration::MAX).as_ms(), u64::MAX);
        assert_eq!(FrameTime::from_ms(u64::MAX).as_cs(), u32::MAX);
    }
}
