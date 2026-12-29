//! When a `\t` animation runs and how far it is at a moment.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

use crate::utils::{c_atof, c_atoi};

/// The times and the acceleration of a `\t`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransformTiming {
    /// Start in milliseconds after the event's start
    pub start_ms: i32,
    /// End in milliseconds after the event's start; 0 stands for the end of
    /// the event
    pub end_ms: i32,
    /// Exponent of the progress (1 linear, above 1 slow at first)
    pub accel: f64,
}

impl TransformTiming {
    /// Parse the numbers before the tags of a `\t`: nothing, `accel`,
    /// `start,end` or `start,end,accel`. Empty ones are left out. `None` for
    /// more numbers than that, which libass ignores the whole `\t` for.
    pub(super) fn parse(numbers: &str) -> Option<Self> {
        let numbers: Vec<&str> = numbers
            .split(',')
            .map(str::trim)
            .filter(|number| !number.is_empty())
            .collect();
        let (start_ms, end_ms, accel) = match numbers.as_slice() {
            [] => (0, 0, 1.0),
            [accel] => (0, 0, c_atof(accel)),
            [start, end] => (c_atof(start) as i32, c_atof(end) as i32, 1.0),
            [start, end, accel] => (c_atoi(start), c_atoi(end), c_atof(accel)),
            _ => return None,
        };
        Some(Self {
            start_ms,
            end_ms,
            accel,
        })
    }

    /// How far the animation is `now_ms` after the start of an event that
    /// lasts `duration_ms`, from 0 (not started) to 1 (done). A negative
    /// acceleration gives values above 1, as in libass.
    #[must_use]
    pub fn progress(&self, now_ms: u32, duration_ms: u32) -> f64 {
        let (now, start) = (f64::from(now_ms), f64::from(self.start_ms));
        let end = match self.end_ms {
            0 => f64::from(duration_ms),
            end_ms => f64::from(end_ms),
        };
        if now < start {
            0.0
        } else if now >= end {
            1.0
        } else {
            ((now - start) / (end - start)).powf(self.accel)
        }
    }
}
