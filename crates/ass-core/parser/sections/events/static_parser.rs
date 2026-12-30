//! Stateless event-line parsing for incremental re-parsing.
//!
//! Exposes [`EventsParser::parse_event_line`], a static entry point that parses
//! a single event line against an explicit format specification without needing
//! a live parser instance, returning [`ParseError`] on malformed input.

use super::fields::{read_event, split_event_type, DEFAULT_FORMAT};
use super::EventsParser;
use crate::parser::{
    ast::{Event, Span},
    errors::ParseError,
};

impl<'a> EventsParser<'a> {
    /// Parse a single event line (make existing internal method public)
    ///
    /// Parses a single event line using the provided format specification.
    /// This method is exposed for incremental parsing support.
    ///
    /// # Arguments
    ///
    /// * `line` - The event line to parse (e.g., "Dialogue: 0,0:00:00.00,0:00:05.00,Default,,0,0,0,,Text")
    /// * `format` - The format fields from the Format line
    /// * `line_number` - The line number for error reporting and the event's span,
    ///   whose offsets are left at 0
    ///
    /// # Returns
    ///
    /// Parsed Event or error if the line is malformed
    ///
    /// # Errors
    ///
    /// Returns [`ParseError::InvalidEventType`] if the line doesn't start with a valid event type
    /// Returns [`ParseError::InsufficientFields`] if the line has fewer fields than expected by format
    pub fn parse_event_line(
        line: &'a str,
        format: &[&'a str],
        line_number: u32,
    ) -> core::result::Result<Event<'a>, ParseError> {
        let (event_type, data) = split_event_type(line).ok_or(ParseError::InvalidEventType {
            line: line_number as usize,
        })?;
        let format = if format.is_empty() {
            &DEFAULT_FORMAT
        } else {
            format
        };
        let span = Span::new(0, 0, line_number, 1);

        read_event(event_type, data, format, span).map_err(|missing| {
            ParseError::InsufficientFields {
                expected: missing.expected,
                found: missing.found,
                line: line_number as usize,
            }
        })
    }
}
