//! Tests of the lines after an unknown section header.

use super::*;
use crate::parser::ast::Section;
use alloc::vec::Vec;

const STYLES: &str = "[V4+ Styles]\nFormat: Name, Fontname\nStyle: One,Arial\n";
const EVENTS: &str = "[Events]\nFormat: Start, End, Text\nDialogue: 0:00:00.00,0:00:01.00,One\n";

/// The kinds of the sections of `content`, each with the number of its entries.
fn sections(content: &str) -> Vec<(&'static str, usize)> {
    let script = Parser::new(content).parse();
    let sections = script.sections().iter();
    let count = |section: &Section<'_>| match section {
        Section::ScriptInfo(info) => info.fields.len(),
        Section::Styles(styles) => styles.len(),
        Section::Events(events) => events.len(),
        Section::Fonts(fonts) => fonts.len(),
        Section::Graphics(graphics) => graphics.len(),
    };
    sections
        .map(|section| (section.section_type().header_name(), count(section)))
        .collect()
}

#[test]
fn they_belong_to_the_section_before() {
    let events = format!("{EVENTS}[Other]\nkey: value\nDialogue: 0:00:01.00,0:00:02.00,Two\n");
    assert_eq!(sections(&events), [("Events", 1), ("Events", 1)]);
    let styles = format!("{STYLES}[Broken\nStyle: Two,Arial\n{EVENTS}");
    let expected = [("V4+ Styles", 1), ("V4+ Styles", 1), ("Events", 1)];
    assert_eq!(sections(&styles), expected);
}

#[test]
fn unknown_headers_are_still_reported() {
    let content = alloc::format!("{EVENTS}[Other]\nDialogue: 0:00:01.00,0:00:02.00,Two\n");
    let script = Parser::new(&content).parse();
    let mut messages = script.issues().iter().map(|issue| &issue.message);
    assert!(messages.any(|message| message.contains("Unknown section")));
}

#[test]
fn only_known_settings_are_taken_from_them() {
    let info = "[Script Info]\nTitle: a\n[Aegisub Project Garbage]\nScroll Position: 3\n";
    assert_eq!(sections(info), [("Script Info", 1)]);
    let content = alloc::format!("{info}no key\nPlayResX: 640\n");
    assert_eq!(sections(&content), [("Script Info", 1), ("Script Info", 1)]);
}

#[test]
fn nothing_is_made_of_lines_that_mean_nothing() {
    let start = alloc::format!("{STYLES}{EVENTS}");
    let count = Parser::new(&start).parse().issues().len();
    let content = alloc::format!("{start}[Extradata]\nData: 1,a,b\n\n[More]\n");
    assert_eq!(sections(&content), [("V4+ Styles", 1), ("Events", 1)]);
    assert_eq!(Parser::new(&content).parse().issues().len(), count + 2);
}

/// libass takes them for more data of the font.
#[test]
fn they_are_left_out_after_fonts() {
    let content = alloc::format!(
        "{EVENTS}[Fonts]\nfontname: a.ttf\n1W&U\n[Other]\nDialogue: 0:00:01.00,0:00:02.00,Two\n"
    );
    assert_eq!(sections(&content), [("Events", 1), ("Fonts", 1)]);
}

#[test]
fn a_format_counts_until_the_next_one() {
    let content = alloc::format!(
        "{EVENTS}[Events]\nDialogue: 0:00:01.00,0:00:02.00,Two\nFormat: End, Start, Text\nDialogue: 0:00:03.00,0:00:02.00,Three\n"
    );
    let script = Parser::new(&content).parse();
    let Some(Section::Events(events)) = script.sections().last() else {
        panic!("events");
    };
    let starts: Vec<_> = events.iter().map(|event| event.start).collect();
    assert_eq!(starts, ["0:00:01.00", "0:00:02.00"]);
    assert_eq!(script.events_format(), Some(&["End", "Start", "Text"][..]));
}

#[test]
fn a_header_with_spaces_in_its_brackets_is_unknown() {
    let line = "Dialogue: 0:00:01.00,0:00:02.00,Two\n";
    let content = format!("{EVENTS}[ Script Info ]\n{line}[Events ]\n{line}");
    assert_eq!(
        sections(&content),
        [("Events", 1), ("Events", 1), ("Events", 1)]
    );
}

/// The same setting without the space counts.
#[test]
fn a_setting_with_a_space_before_its_colon_is_unknown() {
    let content = "[Script Info]\nPlayResX : 1280\n PlayResY: 720\n";
    let script = Parser::new(content).parse();
    let Some(Section::ScriptInfo(info)) = script.sections().first() else {
        panic!("script info");
    };
    assert_eq!(info.get_field("PlayResX"), None);
    assert_eq!(info.get_field("PlayResY"), Some("720"));
}

/// To libass, `[Graphics]` is unknown.
#[test]
fn lines_in_graphics_belong_to_the_section_before() {
    let line = "Dialogue: 0:00:01.00,0:00:02.00,Two\n";
    let content = format!("{EVENTS}[Graphics]\nfilename: a.png\n[W&U\n\n{line}[Fonts]\n");
    let expected = [("Events", 1), ("Events", 1), ("Graphics", 1), ("Fonts", 0)];
    assert_eq!(sections(&content), expected);
    let content = format!("{EVENTS}[Graphics]\nfilename: a.png\n1W&U\n[W&U\n");
    assert_eq!(sections(&content), [("Events", 1), ("Graphics", 1)]);
    assert_eq!(Parser::new(&content).parse().issues(), []);
}

/// The rest of its line stays, for others to report it.
#[test]
fn no_line_counts_after_a_null_character() {
    let line = "Dialogue: 0:00:01.00,0:00:02.00,Two";
    let content = format!("{EVENTS}{line}\0 more\n{line}\n");
    let script = Parser::new(&content).parse();
    let Some(Section::Events(events)) = script.sections().last() else {
        panic!("events");
    };
    let texts: Vec<_> = events.iter().map(|event| event.text).collect();
    assert_eq!(texts, ["One", "Two\0 more"]);
    assert_eq!(script.source(), content);
    assert_eq!(script.issues().len(), 1);
}
