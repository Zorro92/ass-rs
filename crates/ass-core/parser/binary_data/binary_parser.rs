//! Generic embedded data parser for `[Fonts]` and `[Graphics]`.
//!
//! Defines [`BinaryDataParser`], the position-tracked engine shared by the
//! font and graphic section parsers.

use alloc::vec::Vec;

use crate::parser::{
    ast::{SectionType, Span},
    position_tracker::{first_line, PositionTracker},
};

/// Generic parser for binary data sections (`[Fonts\]` and `[Graphics]`)
pub(super) struct BinaryDataParser<'a, T> {
    /// Position tracker for accurate span generation
    tracker: PositionTracker<'a>,
    /// Expected key for entries (e.g., "fontname" or "filename")
    entry_key: &'static str,
    /// Function to construct AST node from filename, data lines, and span
    constructor: fn(&'a str, Vec<&'a str>, Span) -> T,
}

impl<'a, T> BinaryDataParser<'a, T> {
    /// Create new binary data parser
    pub fn new(
        source: &'a str,
        position: usize,
        line: usize,
        entry_key: &'static str,
        constructor: fn(&'a str, Vec<&'a str>, Span) -> T,
    ) -> Self {
        Self {
            tracker: PositionTracker::new_at(
                source,
                position,
                u32::try_from(line).unwrap_or(u32::MAX),
                1,
            ),
            entry_key,
            constructor,
        }
    }

    /// Parse complete binary data section
    ///
    /// Returns (entries, `final_position`, `final_line`)
    pub fn parse(mut self) -> (Vec<T>, usize, usize) {
        let mut entries = Vec::new();

        while !self.tracker.is_at_end() && !self.at_next_section() {
            self.skip_whitespace_and_comments();

            if self.tracker.is_at_end() || self.at_next_section() {
                break;
            }

            if let Some(entry) = self.parse_entry() {
                entries.push(entry);
            }
        }

        let final_position = self.tracker.offset();
        let final_line = self.tracker.line() as usize;
        (entries, final_position, final_line)
    }

    /// Parse single entry (key: + data lines)
    fn parse_entry(&mut self) -> Option<T> {
        let entry_start = self.tracker.checkpoint();
        let line = self.tracker.current_line();

        if let Some(filename) = self.entry_name(line) {
            self.tracker.skip_line();

            let (data_lines, entry_end) = self.collect_data_lines();
            let span = entry_end.span_from(&entry_start);

            return Some((self.constructor)(filename, data_lines, span));
        }

        self.tracker.skip_line();
        None
    }

    /// Collect the data lines of an entry, up to the next entry or section,
    /// and where the last one ends. There can be empty lines between them, but
    /// only what is encoded counts after one.
    fn collect_data_lines(&mut self) -> (Vec<&'a str>, PositionTracker<'a>) {
        let mut data_lines = Vec::new();
        let mut end = self.tracker.checkpoint();
        let mut after_empty_line = false;

        while !self.tracker.is_at_end() && !self.at_next_section() {
            let data_line = self.tracker.current_line();
            let trimmed = data_line.trim();

            if self.entry_name(data_line).is_some() {
                break;
            }
            if trimmed.is_empty() {
                after_empty_line = true;
                self.tracker.skip_line();
                continue;
            }

            if !is_encoded(trimmed) {
                // Skip comment lines
                if trimmed.starts_with(';') || trimmed.starts_with('!') {
                    self.tracker.skip_line();
                    continue;
                }

                // Stop at hash comments
                if after_empty_line || trimmed.starts_with("# ") {
                    break;
                }
            }

            data_lines.push(data_line);
            self.tracker.skip_line();
            end = self.tracker.checkpoint();
        }

        (data_lines, end)
    }

    /// The name an entry's first line gives (`fontname: name`)
    fn entry_name(&self, line: &'a str) -> Option<&'a str> {
        let (key, name) = line.split_once(':')?;
        (key.trim() == self.entry_key).then(|| name.trim())
    }

    /// Check if at start of next section
    fn at_next_section(&self) -> bool {
        let remaining = self.tracker.remaining().trim_start();
        let Some(header) = remaining.strip_prefix('[') else {
            return false;
        };
        let header = first_line(header);
        let name = header.split_once(']').map(|(name, _)| name);
        !is_encoded(header) || name.and_then(SectionType::from_header_name).is_some()
    }

    /// Skip whitespace and comment lines
    fn skip_whitespace_and_comments(&mut self) {
        loop {
            self.tracker.skip_whitespace();

            let remaining = self.tracker.remaining();
            if remaining.is_empty() {
                break;
            }

            if remaining.starts_with(';') || remaining.starts_with("!:") {
                self.tracker.skip_line();
                continue;
            }

            // Check for newlines in whitespace
            if remaining.starts_with('\n') {
                self.tracker.advance(1);
                continue;
            }

            break;
        }
    }
}

/// Whether every character of a line is one of the encoding's, from `!` to
/// `` ` ``. A comment has a space and most section headers have a lower-case
/// letter, which are not, so data can start with the characters that start these.
fn is_encoded(line: &str) -> bool {
    line.trim_end().bytes().all(|b| matches!(b, b'!'..=b'`'))
}
