//! Standalone single-line style parsing for incremental updates.
//!
//! Provides [`StylesParser::parse_style_line`], a stateless entry point used by
//! incremental parsing to materialize a single [`Style`] from a line and format.

use super::fields::{read_style, DEFAULT_FORMAT};
use super::StylesParser;
use crate::parser::{
    ast::{Span, Style},
    errors::ParseError,
};

impl<'a> StylesParser<'a> {
    /// Parse a single style line
    ///
    /// Parses a single style definition line using the provided format specification.
    /// This method is exposed for incremental parsing support.
    ///
    /// # Arguments
    ///
    /// * `line` - The style line to parse (without "Style:" prefix)
    /// * `format` - The format fields from the Format line
    /// * `line_number` - The line number for error reporting and the style's span,
    ///   whose offsets are left at 0
    ///
    /// # Returns
    ///
    /// Parsed Style or error if the line is malformed
    ///
    /// # Errors
    ///
    /// Returns [`ParseError::InsufficientFields`] if the line has fewer fields than expected by format
    pub fn parse_style_line(
        line: &'a str,
        format: &[&'a str],
        line_number: u32,
    ) -> core::result::Result<Style<'a>, ParseError> {
        let format = if format.is_empty() {
            &DEFAULT_FORMAT
        } else {
            format
        };
        let read = read_style(line, format, Span::new(0, 0, line_number, 1));

        if read.found < format.len() {
            return Err(ParseError::InsufficientFields {
                expected: format.len(),
                found: read.found,
                line: line_number as usize,
            });
        }
        Ok(read.style)
    }
}
