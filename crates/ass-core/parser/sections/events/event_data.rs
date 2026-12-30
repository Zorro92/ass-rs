//! Event-line parsing for the `[Events]` section.
//!
//! Reads one line with the section's format and collects an issue for a line
//! that has too few fields.

use super::fields::{read_event, split_event_type, DEFAULT_FORMAT};
use super::EventsParser;
use crate::parser::{
    ast::{Event, Span},
    errors::{IssueCategory, IssueSeverity, ParseIssue},
};
use alloc::format;

impl<'a> EventsParser<'a> {
    /// Parse single event line (Dialogue, Comment, etc.), which is at `span`
    pub(super) fn parse_event_line_internal(
        &mut self,
        line: &'a str,
        span: Span,
    ) -> Option<Event<'a>> {
        let (event_type, data) = split_event_type(line)?;
        let format = self.format.as_deref().unwrap_or(&DEFAULT_FORMAT);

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
                    span.line as usize,
                ));
                None
            }
        }
    }
}
