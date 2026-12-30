//! Event-line parsing for the `[Events]` section.
//!
//! Reads one line with the section's format and collects an issue for a line
//! that has too few fields.

use super::fields::{read_event, split_event_type, DEFAULT_FORMAT};
use super::EventsParser;
use crate::parser::{
    ast::Event,
    errors::{IssueCategory, IssueSeverity, ParseIssue},
    position_tracker::PositionTracker,
};
use alloc::format;

impl<'a> EventsParser<'a> {
    /// Parse single event line (Dialogue, Comment, etc.)
    pub(super) fn parse_event_line_internal(
        &mut self,
        line: &'a str,
        line_start: &PositionTracker<'a>,
    ) -> Option<Event<'a>> {
        let (event_type, data) = split_event_type(line)?;
        let format = self.format.as_deref().unwrap_or(&DEFAULT_FORMAT);
        let span = line_start.span_for(self.tracker.current_line().len());

        match read_event(event_type, data, format, span) {
            Ok(event) => Some(event),
            Err(missing) => {
                self.issues.push(ParseIssue::new(
                    IssueSeverity::Warning,
                    IssueCategory::Format,
                    format!(
                        "Event line has {} fields, expected at least {}",
                        missing.found, missing.expected
                    ),
                    line_start.line() as usize,
                ));
                None
            }
        }
    }
}
