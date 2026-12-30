//! Cursor navigation and error-recovery helpers.
//!
//! Provides the low-level position-advancing routines used during parsing:
//! section boundary detection, line skipping, whitespace/comment skipping, and
//! error-recovery scanning that suggests likely section headers.

use super::Parser;
use crate::parser::position_tracker::{after_first_line, first_line};
use alloc::string::{String, ToString};

/// Whether `c` means nothing before a line. Files that were joined have byte
/// order marks in the middle.
fn is_blank(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

impl Parser<'_> {
    /// Check if at start of next section
    pub(super) fn at_next_section(&self) -> bool {
        let remaining = self.source[self.position..].trim_start_matches(is_blank);

        // Check if this looks like a complete section header (has closing ])
        remaining.starts_with('[') && first_line(remaining).contains(']')
    }

    /// Skip to next line
    pub(super) fn skip_line(&mut self) {
        if let Some(rest) = after_first_line(&self.source[self.position..]) {
            self.position = self.source.len() - rest.len();
            self.line += 1;
        } else {
            self.position = self.source.len();
        }
    }

    /// Skip whitespace and comment lines
    pub(super) fn skip_whitespace_and_comments(&mut self) {
        while self.position < self.source.len() {
            let remaining = &self.source[self.position..];
            let trimmed = remaining.trim_start_matches(is_blank);

            if trimmed.starts_with(';') || trimmed.starts_with("!:") {
                self.skip_line();
            } else if trimmed != remaining {
                self.position += remaining.len() - trimmed.len();
            } else {
                break;
            }
        }
    }

    /// Skip to next section for error recovery
    pub(super) fn skip_to_next_section(&mut self) -> Option<String> {
        let mut suggestion = None;
        let start_position = self.position;

        while self.position < self.source.len() {
            if self.at_next_section() {
                break;
            }

            // Look for patterns that suggest what section this might be
            let line = first_line(&self.source[self.position..]);

            if !line.is_empty() {
                // Check for common section entry patterns
                if suggestion.is_none() {
                    if line.trim_start().starts_with("Style:") {
                        suggestion = Some("Did you mean '[V4+ Styles]'?".to_string());
                    } else if line.trim_start().starts_with("Dialogue:")
                        || line.trim_start().starts_with("Comment:")
                    {
                        suggestion = Some("Did you mean '[Events]'?".to_string());
                    } else if line.trim_start().starts_with("Title:")
                        || line.trim_start().starts_with("ScriptType:")
                    {
                        suggestion = Some("Did you mean '[Script Info]'?".to_string());
                    } else if line.trim_start().starts_with("Format:") {
                        // Format lines could be in styles or events
                        let remaining = &self.source[self.position..];
                        if remaining.contains("Dialogue:") {
                            suggestion = Some("Did you mean '[Events]'?".to_string());
                        } else if remaining.contains("Style:") {
                            suggestion = Some("Did you mean '[V4+ Styles]'?".to_string());
                        }
                    }
                }
            }

            self.skip_line();

            // Prevent infinite loop: if we haven't advanced, force advance by one character
            if self.position == start_position {
                self.position = (self.position + 1).min(self.source.len());
                break;
            }
        }

        suggestion
    }
}
