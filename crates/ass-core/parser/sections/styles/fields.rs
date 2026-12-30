//! The fields of a style line, for the section parser and for single lines.

use crate::parser::ast::{Span, Style};
use alloc::vec::Vec;

/// The fields of a style when a script doesn't name them.
pub(super) const DEFAULT_FORMAT: [&str; 23] = [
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
];

/// The fields of a style in a `[V4 Styles]` section that doesn't name them.
pub(super) const DEFAULT_V4_FORMAT: [&str; 18] = [
    "Name",
    "Fontname",
    "Fontsize",
    "PrimaryColour",
    "SecondaryColour",
    "TertiaryColour",
    "BackColour",
    "Bold",
    "Italic",
    "BorderStyle",
    "Outline",
    "Shadow",
    "Alignment",
    "MarginL",
    "MarginR",
    "MarginV",
    "AlphaLevel",
    "Encoding",
];

/// A style as read from its line.
pub(super) struct StyleLine<'a> {
    /// The style. The fields that the line doesn't have are empty and, unlike
    /// empty ones that it has, not a part of the source.
    pub(super) style: Style<'a>,
    /// How many fields the line has without the name of a parent.
    pub(super) found: usize,
}

/// Read a style from its `line`, whose fields are named by `format`. If there is
/// nothing after the last comma, the line doesn't have that field.
pub(super) fn read_style<'a>(line: &'a str, format: &[&str], span: Span) -> StyleLine<'a> {
    let (own_fields, parent) = split_parent(line, format.len());
    let mut parts: Vec<&str> = own_fields.split(',').collect();
    let found = parts.len();
    parts.truncate(own_fields.trim_end().split_terminator(',').count());
    let raw_field = |name: &str| {
        let place = format
            .iter()
            .position(|field| field.eq_ignore_ascii_case(name))?;
        Some(parts.get(place).copied().unwrap_or_default())
    };
    let optional_field = |name: &str| raw_field(name).map(str::trim);
    let get_field = |name: &str| optional_field(name).unwrap_or_default();

    let style = Style {
        name: raw_field("Name").map_or("", str::trim_start),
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
    };
    StyleLine { style, found }
}

/// Split `*Parent,` off a style `line` that builds on another style: a line with
/// one more field than the `field_count` of the format. In any other line a star
/// belongs to the style's own name, as in the `*Default` of old scripts.
fn split_parent(line: &str, field_count: usize) -> (&str, Option<&str>) {
    let has_parent =
        line.trim_start().starts_with('*') && line.split(',').count() == field_count + 1;
    match line.split_once(',') {
        Some((parent, own_fields)) if has_parent => {
            let parent = parent.trim_start().trim_start_matches('*').trim();
            (own_fields, Some(parent))
        }
        _ => (line, None),
    }
}
