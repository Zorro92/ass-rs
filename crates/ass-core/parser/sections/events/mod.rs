//! Events section parser for ASS scripts.
//!
//! Handles parsing of the `[Events]` section which contains dialogue, comments,
//! and other timed events with format specifications and event entries.

mod event_data;
mod fields;
mod parser;
mod static_parser;

#[cfg(test)]
mod static_tests;
#[cfg(test)]
mod streaming_tests;

use crate::parser::{errors::ParseIssue, position_tracker::PositionTracker};
use alloc::vec::Vec;
use fields::EventFormat;

/// The text of an event out of its `field`, the last one of the line. The
/// spaces before the text belong to it. Of those after it libass drops only
/// spaces and tabs, not wider or unbreakable ones.
fn event_text(field: &str) -> &str {
    field.trim_end_matches([' ', '\t', '\r', '\n'])
}

/// Parser for `[Events]` section content
///
/// Parses format definitions and event entries from the events section.
/// Uses format mapping to handle different field orderings and event types.
///
/// # Performance
///
/// - Time complexity: O(n * m) for n events and m fields per event
/// - Memory: Zero allocations via lifetime-generic spans
/// - Target: <2ms for typical event sections with 1000 events
pub struct EventsParser<'a> {
    /// Position tracker for accurate span generation
    tracker: PositionTracker<'a>,
    /// Parse issues and warnings collected during parsing
    issues: Vec<ParseIssue>,
    /// Format fields for the events section
    format: Option<Vec<&'a str>>,
    /// What the fields of a line are for
    columns: EventFormat,
}
