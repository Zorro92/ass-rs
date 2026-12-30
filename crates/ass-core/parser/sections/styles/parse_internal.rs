//! Internal stateful style-line parsing for the section driver.
//!
//! Implements [`StylesParser::parse_style_line_internal`], which records issues
//! on the parser while materializing a [`Style`] during a full-section parse.

use super::{split_parent, StylesParser};
use crate::parser::{
    ast::Style,
    errors::{IssueCategory, IssueSeverity, ParseIssue},
    position_tracker::PositionTracker,
};
use alloc::{format, vec::Vec};

impl<'a> StylesParser<'a> {
    /// Parse single style definition line. The fields that a short line doesn't
    /// have are left empty, but one without any value is no style.
    pub(super) fn parse_style_line_internal(
        &mut self,
        line: &'a str,
        line_start: &PositionTracker<'a>,
    ) -> Option<Style<'a>> {
        let format = self.format.as_deref().unwrap_or(&[
            "Name",
            "Fontname",
            "Fontsize",
            "PrimaryColour",
            "SecondaryColour",
            "OutlineColour",
            "BackColour",
            "Bold",
            "Italic",
            "Underline",
            "StrikeOut",
            "ScaleX",
            "ScaleY",
            "Spacing",
            "Angle",
            "BorderStyle",
            "Outline",
            "Shadow",
            "Alignment",
            "MarginL",
            "MarginR",
            "MarginV",
            "Encoding",
        ]);

        let (own_fields, parent) = split_parent(line, format.len());
        let parts: Vec<&str> = own_fields.split(',').collect();

        if parts.len() != format.len() {
            self.issues.push(ParseIssue::new(
                IssueSeverity::Warning,
                IssueCategory::Format,
                format!(
                    "Style line has {} fields, expected {}",
                    parts.len(),
                    format.len()
                ),
                line_start.line() as usize,
            ));
        }
        if own_fields.trim().is_empty() {
            return None;
        }

        let raw_field = |name: &str| -> &'a str {
            format
                .iter()
                .position(|&field| field.eq_ignore_ascii_case(name))
                .and_then(|idx| parts.get(idx))
                .copied()
                .unwrap_or_default()
        };
        let get_field = |name: &str| raw_field(name).trim();
        let optional_field = |name: &str| {
            format
                .iter()
                .any(|&field| field.eq_ignore_ascii_case(name))
                .then(|| get_field(name))
        };

        // Calculate span for this style line
        let full_line = self.tracker.current_line();
        let span = line_start.span_for(full_line.len());

        Some(Style {
            name: raw_field("Name").trim_start(),
            parent,
            fontname: get_field("Fontname"),
            fontsize: get_field("Fontsize"),
            primary_colour: get_field("PrimaryColour"),
            secondary_colour: get_field("SecondaryColour"),
            outline_colour: get_field("OutlineColour"),
            back_colour: get_field("BackColour"),
            bold: get_field("Bold"),
            italic: get_field("Italic"),
            underline: get_field("Underline"),
            strikeout: get_field("StrikeOut"),
            scale_x: get_field("ScaleX"),
            scale_y: get_field("ScaleY"),
            spacing: get_field("Spacing"),
            angle: get_field("Angle"),
            border_style: get_field("BorderStyle"),
            outline: get_field("Outline"),
            shadow: get_field("Shadow"),
            alignment: get_field("Alignment"),
            margin_l: get_field("MarginL"),
            margin_r: get_field("MarginR"),
            margin_v: get_field("MarginV"),
            margin_t: optional_field("MarginT"),
            margin_b: optional_field("MarginB"),
            encoding: get_field("Encoding"),
            relative_to: optional_field("RelativeTo"),
            alpha_level: optional_field("AlphaLevel"),
            span,
        })
    }
}
