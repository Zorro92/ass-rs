//! Single-section header parsing and dispatch.
//!
//! Implements [`Parser::parse_section`], which reads a section header and
//! delegates to the appropriate specialized parser, updating parser state and
//! recovering from unknown or malformed sections.

use super::Parser;
use crate::{
    parser::{
        ast::{Section, SectionType},
        binary_data::{FontsParser, GraphicsParser},
        errors::{IssueCategory, IssueSeverity, ParseError, ParseIssue},
        position_tracker::first_line,
        sections::{EventsParser, ScriptInfoParser, StylesParser},
    },
    utils::CoreError,
    Result,
};
use alloc::string::ToString;

/// The `[Script Info]` keys that change how a script is drawn.
const SETTINGS: [&str; 11] = [
    "ScriptType",
    "PlayResX",
    "PlayResY",
    "LayoutResX",
    "LayoutResY",
    "WrapStyle",
    "ScaledBorderAndShadow",
    "YCbCr Matrix",
    "Kerning",
    "Language",
    "Timer",
];

impl<'a> Parser<'a> {
    /// Parse a single section (e.g., [Script Info])
    pub(super) fn parse_section(&mut self) -> Result<Section<'a>> {
        let remaining = &self.source[self.position..];
        let header_line = first_line(remaining);
        let Some(header) = header_line.strip_prefix('[') else {
            return Err(CoreError::from(ParseError::ExpectedSectionHeader {
                line: self.line,
            }));
        };
        let unclosed = ParseError::UnclosedSectionHeader { line: self.line };
        self.skip_line();

        let Some((name, _)) = header.split_once(']') else {
            self.resume_section();
            return Err(CoreError::from(unclosed));
        };
        if let Some(section_type) = SectionType::from_header_name(name) {
            match section_type {
                SectionType::Graphics => {}
                SectionType::Fonts => self.resumable = None,
                _ => self.resumable = Some(section_type),
            }
            if section_type == SectionType::Styles {
                self.v4_styles = name.eq_ignore_ascii_case("V4 Styles");
            }
            let content = (self.position, self.line);
            let section = self.parse_content(section_type)?;
            if section_type == SectionType::Graphics && self.resumable.is_some() {
                self.resume_in(content);
            }
            return Ok(section);
        }

        #[cfg(feature = "plugins")]
        if self.registry.is_some() {
            // Try to process unknown section with registered processors
            if let Some(result) = self.try_process_with_registry(name, self.line) {
                return result;
            }
        }

        let content = (self.position, self.line);
        let suggestion = self.skip_to_next_section();
        let error = ParseError::UnknownSection {
            section: name.to_string(),
            line: self.line,
        };

        // Add suggestion to issues if we found one
        if let Some(suggestion_text) = suggestion {
            self.issues.push(ParseIssue {
                severity: IssueSeverity::Info,
                category: IssueCategory::Structure,
                message: suggestion_text,
                line: self.line,
                column: Some(0),
                span: None,
                suggestion: None,
            });
        }

        (self.position, self.line) = content;
        self.resume_section();
        Err(CoreError::from(error))
    }

    /// Parse the lines after the header of a section.
    fn parse_content(&mut self, section_type: SectionType) -> Result<Section<'a>> {
        let (source, position, line) = (self.source, self.position, self.line);
        let (section, final_position, final_line) = match section_type {
            SectionType::ScriptInfo => {
                let parser = ScriptInfoParser::new(source, position, line);
                let (section, version, issues, final_position, final_line) =
                    parser.parse().map_err(CoreError::from)?;
                if let Some(version) = version {
                    self.version = version;
                }
                self.issues.extend(issues);
                (section, final_position, final_line)
            }
            SectionType::Styles => {
                let parser = match &self.styles_format {
                    Some(format) => {
                        let line = u32::try_from(line).unwrap_or(u32::MAX);
                        StylesParser::with_format(source, format, position, line)
                    }
                    None if self.v4_styles => StylesParser::new_v4(source, position, line),
                    None => StylesParser::new(source, position, line),
                };
                let (section, format, issues, final_position, final_line) =
                    parser.parse().map_err(CoreError::from)?;
                self.styles_format = format;
                self.issues.extend(issues);
                (section, final_position, final_line)
            }
            SectionType::Events => {
                let parser = self.events_format.as_ref().map_or_else(
                    || EventsParser::new(source, position, line),
                    |format| {
                        let line = u32::try_from(line).unwrap_or(u32::MAX);
                        EventsParser::with_format(source, format, position, line)
                    },
                );
                let (section, format, issues, final_position, final_line) =
                    parser.parse().map_err(CoreError::from)?;
                self.events_format = format;
                self.issues.extend(issues);
                (section, final_position, final_line)
            }
            SectionType::Fonts => FontsParser::parse(source, position, line),
            SectionType::Graphics => GraphicsParser::parse(source, position, line),
        };
        self.position = final_position;
        self.line = final_line;
        Ok(section)
    }

    /// Parse the lines from `start` up to here once more, for the section before.
    /// To libass `[Graphics]` is an unknown header. Data can look like a header
    /// too, but means nothing in other sections.
    fn resume_in(&mut self, start: (usize, usize)) {
        let end = (self.position, self.line);
        let known_issues = self.issues.len();
        (self.position, self.line) = start;
        while self.position < end.0 {
            self.resume_section();
            self.skip_line();
        }
        self.issues.truncate(known_issues);
        (self.position, self.line) = end;
    }

    /// Parse the lines after a header that is unknown or broken. As in libass,
    /// they still belong to the section before it. A new section is made of
    /// them if any of them mean something there.
    fn resume_section(&mut self) {
        let Some(section_type) = self.resumable else {
            return;
        };
        let known_issues = self.issues.len();
        let section = match self.parse_content(section_type) {
            Ok(Section::ScriptInfo(mut info)) => {
                info.fields.retain(|(key, _)| SETTINGS.contains(key));
                (!info.fields.is_empty()).then_some(Section::ScriptInfo(info))
            }
            Ok(Section::Styles(styles)) if styles.is_empty() => None,
            Ok(Section::Events(events)) if events.is_empty() => None,
            result => result.ok(),
        };
        if section.is_none() {
            self.issues.truncate(known_issues);
        }
        self.sections.extend(section);
    }
}
