//! Internal stateful style-line parsing for the section driver.
//!
//! Implements [`StylesParser::parse_style_line_internal`], which records issues
//! on the parser while materializing a [`Style`] during a full-section parse.

use super::fields::{read_style, DEFAULT_FORMAT};
use super::StylesParser;
use crate::parser::{
    ast::Style,
    errors::{IssueCategory, IssueSeverity, ParseIssue},
    position_tracker::PositionTracker,
};
use alloc::format;

impl<'a> StylesParser<'a> {
    /// Parse single style definition line. The fields that a short line doesn't
    /// have are left empty, but one without any value is no style.
    pub(super) fn parse_style_line_internal(
        &mut self,
        line: &'a str,
        line_start: &PositionTracker<'a>,
    ) -> Option<Style<'a>> {
        let format = self.format.as_deref().unwrap_or(&DEFAULT_FORMAT);
        let span = line_start.span_for(self.tracker.current_line().len());
        let read = read_style(line, format, span);

        if read.found != format.len() {
            self.issues.push(ParseIssue::new(
                IssueSeverity::Warning,
                IssueCategory::Format,
                format!(
                    "Style line has {} fields, expected {}",
                    read.found,
                    format.len()
                ),
                line_start.line() as usize,
            ));
        }
        (!line.trim().is_empty()).then_some(read.style)
    }
}
