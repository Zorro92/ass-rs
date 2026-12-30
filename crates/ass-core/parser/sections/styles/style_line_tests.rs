//! Tests for the standalone [`StylesParser::parse_style_line`] entry point.

use super::*;
use crate::parser::errors::ParseError;
use alloc::vec;

#[test]
fn test_public_parse_style_line() {
    let format = vec![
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
    let line = "Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,0,0,0,1";

    let result = StylesParser::parse_style_line(line, &format, 1);
    assert!(result.is_ok());

    let style = result.unwrap();
    assert_eq!(style.name, "Default");
    assert_eq!(style.fontname, "Arial");
    assert_eq!(style.fontsize, "20");
    assert!(style.parent.is_none());
}

#[test]
fn test_parse_style_line_with_inheritance() {
    let format = vec![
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
    let line = "*Default,NewStyle,Arial,24,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,1,0,0,0,100,100,0,0,1,0,0,2,0,0,0,1";

    let result = StylesParser::parse_style_line(line, &format, 1);
    assert!(result.is_ok());

    let style = result.unwrap();
    assert_eq!(style.name, "NewStyle");
    assert_eq!(style.parent, Some("Default"));
    assert_eq!(style.fontsize, "24");
}

#[test]
fn test_parse_style_line_insufficient_fields() {
    let format = vec![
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
    let line = "Default,Arial,20"; // Missing fields

    let result = StylesParser::parse_style_line(line, &format, 1);
    assert!(result.is_err());

    if let Err(e) = result {
        assert!(matches!(e, ParseError::InsufficientFields { .. }));
    }
}

#[test]
fn test_parse_style_line_with_empty_format() {
    // Test with empty format array - should use default
    let format = vec![];
    let line = "Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,0,0,0,1";

    let result = StylesParser::parse_style_line(line, &format, 1);
    assert!(result.is_ok());

    let style = result.unwrap();
    assert_eq!(style.name, "Default");
    assert_eq!(style.fontname, "Arial");
}

#[test]
fn ssa_styles_keep_their_alpha_level() {
    let format: Vec<&str> = "Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding"
        .split(", ")
        .collect();
    let line = "Ssa,Arial,20,&HFFFFFF,&H000000,&H000000,&H13206A,0,0,1,6,0,9,10,0,1,&H30,0";
    let style = StylesParser::parse_style_line(line, &format, 1).expect("style");
    assert_eq!(style.alpha_level, Some("&H30"));

    let source = alloc::format!(
        "[Script Info]\nScriptType: v4.00\n\n[V4 Styles]\nFormat: {}\nStyle: {line}\n",
        format.join(", ")
    );
    let script = crate::parser::Script::parse(&source).expect("script");
    let parsed = script.sections().iter().find_map(|section| match section {
        crate::parser::Section::Styles(styles) => styles.first(),
        _ => None,
    });
    assert_eq!(parsed.and_then(|style| style.alpha_level), Some("&H30"));
}

#[test]
fn ass_styles_have_no_alpha_level() {
    let line = "Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,0,0,0,1";
    let style = StylesParser::parse_style_line(line, &[], 1).expect("style");
    assert_eq!(style.alpha_level, None);
}

#[test]
fn test_parse_style_line_starred_name_without_parent() {
    let format = ["Name", "Fontname", "Fontsize"];
    let parse = |line| StylesParser::parse_style_line(line, &format, 1);
    let style = parse(" *Default,Arial,24").unwrap();
    assert_eq!((style.name, style.parent), ("*Default", None));
    let style = parse(" *Default,Sign,Arial,24").unwrap();
    assert_eq!((style.name, style.parent), ("Sign", Some("Default")));
    assert!(parse("*Default,Arial").is_err());
}

#[test]
fn test_parse_style_line_keeps_spaces_after_the_name() {
    let format = ["Name", "Fontname", "Fontsize"];
    let style = StylesParser::parse_style_line(" Sign  , Arial , 24 ", &format, 1).unwrap();
    assert_eq!(
        (style.name, style.fontname, style.fontsize),
        ("Sign  ", "Arial", "24")
    );
}

/// Of a line with still more fields those at its end are left out.
#[test]
fn test_parse_style_line_starred_name_before_too_many_fields() {
    let format = ["Name", "Fontname", "Fontsize"];
    let line = "*Default,Arial,24,&H00FFFFFF,0,0";
    let style = StylesParser::parse_style_line(line, &format, 1).unwrap();
    assert_eq!((style.name, style.parent), ("*Default", None));
    assert_eq!((style.fontname, style.fontsize), ("Arial", "24"));
}

/// It tells a missing field from an empty one.
#[test]
fn test_parse_style_line_missing_fields_are_not_in_the_source() {
    let format = ["Name", "ScaleX", "ScaleY"];
    let is_there = |line: &str, format: &[&'static str]| {
        let style = StylesParser::parse_style_line(line, format, 1).unwrap();
        assert_eq!((style.scale_x, style.scale_y), ("", ""));
        let source = crate::Spans::new(line);
        [style.scale_x, style.scale_y].map(|field| source.validate_span(field))
    };
    assert_eq!(is_there("Sign,,", &format), [true, false]);
    assert_eq!(is_there("Sign,, ", &format), [true, false]);
    assert_eq!(is_there("Sign, ,,", &format), [true, true]);
    assert_eq!(is_there("Sign", &["Name"]), [false, false]);
}
