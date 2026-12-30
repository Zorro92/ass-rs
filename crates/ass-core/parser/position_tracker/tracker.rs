//! Core [`PositionTracker`] type and its position-advancing operations.
//!
//! Holds the cursor state (byte offset, line, column) over a source string and
//! exposes span-construction helpers used throughout the parser.

use super::{first_line, lines::split_first_line};
use crate::parser::ast::Span;

/// Tracks current position in source text with line/column information
#[derive(Debug, Clone)]
pub struct PositionTracker<'a> {
    /// Source text being tracked
    source: &'a str,
    /// Current byte offset in source
    offset: usize,
    /// Current line number (1-based)
    line: u32,
    /// Current column number (1-based)
    column: u32,
    /// Byte offset of current line start
    line_start: usize,
}

impl<'a> PositionTracker<'a> {
    /// Create a new position tracker for source text
    #[must_use]
    pub const fn new(source: &'a str) -> Self {
        Self {
            source,
            offset: 0,
            line: 1,
            column: 1,
            line_start: 0,
        }
    }

    /// Create a tracker starting at a specific position
    #[must_use]
    pub const fn new_at(source: &'a str, offset: usize, line: u32, column: u32) -> Self {
        Self {
            source,
            offset,
            line,
            column,
            line_start: offset.saturating_sub((column - 1) as usize),
        }
    }

    /// Get current byte offset
    #[must_use]
    pub const fn offset(&self) -> usize {
        self.offset
    }

    /// Get current line number (1-based)
    #[must_use]
    pub const fn line(&self) -> u32 {
        self.line
    }

    /// Get current column number (1-based)
    #[must_use]
    pub const fn column(&self) -> u32 {
        self.column
    }

    /// Advance position by a given number of bytes
    pub fn advance(&mut self, bytes: usize) {
        let end = (self.offset + bytes).min(self.source.len());

        while self.offset < end {
            let is_line_end = match self.source.as_bytes()[self.offset..] {
                [b'\r', next, ..] => next != b'\n',
                [byte, ..] => matches!(byte, b'\n' | b'\r'),
                [] => false,
            };
            self.offset += 1;
            if is_line_end {
                self.line += 1;
                self.column = 1;
                self.line_start = self.offset;
            } else {
                self.column += 1;
            }
        }
    }

    /// Advance to a specific byte offset
    pub fn advance_to(&mut self, target_offset: usize) {
        if target_offset > self.offset {
            self.advance(target_offset - self.offset);
        }
    }

    /// Skip whitespace and update position
    ///
    /// Byte order marks count as whitespace: files that were joined have them
    /// in the middle.
    pub fn skip_whitespace(&mut self) {
        loop {
            match self.source.as_bytes()[self.offset..] {
                [b' ' | b'\t' | b'\r', ..] => self.advance(1),
                [0xEF, 0xBB, 0xBF, ..] => self.advance(3),
                _ => break,
            }
        }
    }

    /// Get the rest of the current line, without its end
    #[must_use]
    pub fn current_line(&self) -> &'a str {
        first_line(self.remaining())
    }

    /// Skip to end of current line
    pub fn skip_line(&mut self) {
        self.take_line();
    }

    /// Get the rest of the current line, without its end, and go to the next one
    pub fn take_line(&mut self) -> &'a str {
        let (line, rest) = split_first_line(self.remaining());
        if let Some(rest) = rest {
            self.offset = self.source.len() - rest.len();
            self.line += 1;
            self.column = 1;
            self.line_start = self.offset;
        } else {
            self.advance_to(self.source.len());
        }
        line
    }

    /// Get remaining source text from current position
    #[must_use]
    pub fn remaining(&self) -> &'a str {
        &self.source[self.offset..]
    }

    /// Check if at end of source
    #[must_use]
    pub const fn is_at_end(&self) -> bool {
        self.offset >= self.source.len()
    }

    /// Create a span from a start position to current position
    #[must_use]
    pub const fn span_from(&self, start: &PositionTracker) -> Span {
        Span::new(start.offset, self.offset, start.line, start.column)
    }

    /// Create a span for a range of bytes from current position
    #[must_use]
    pub const fn span_for(&self, length: usize) -> Span {
        Span::new(self.offset, self.offset + length, self.line, self.column)
    }

    /// Clone current position state
    #[must_use]
    pub const fn checkpoint(&self) -> Self {
        PositionTracker {
            source: self.source,
            offset: self.offset,
            line: self.line,
            column: self.column,
            line_start: self.line_start,
        }
    }
}
