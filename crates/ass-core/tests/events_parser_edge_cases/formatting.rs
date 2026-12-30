//! Format line, empty section, and whitespace handling tests.
//!
//! Covers multiple Format lines, empty event sections, comment-only
//! sections, and event lines with unusual spacing and tab characters.

use ass_core::parser::{Event, Section};
use ass_core::Script;

/// Test multiple Format lines in Events section
#[test]
fn test_multiple_format_lines() {
    let multiple_formats = r"
[Events]
Format: Layer, Start, End, Style, Text
Format: Layer, Start, End, Style, Name, Text
Dialogue: 0,0:00:00.00,0:00:05.00,Default,Speaker,Hello World!
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Comment: 0,0:00:05.00,0:00:10.00,Default,Speaker,0,0,0,,This is a comment
";

    let script = Script::parse(multiple_formats).expect("Script parsing should work");

    // Should handle multiple format lines (probably uses the last one)
    assert_ne!(script.sections().len(), 0);
}

/// Test empty events section
#[test]
fn test_empty_events_section() {
    let empty_section = r"
[Script Info]
Title: Test Empty Events

[Events]

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour
Style: Default,Arial,20,&Hffffff
";

    let script = Script::parse(empty_section).expect("Script parsing should work");

    // Should handle empty events section
    assert_ne!(script.sections().len(), 0);
}

/// Test events section with only comments and whitespace
#[test]
fn test_events_only_comments() {
    let only_comments = r"
[Events]
; This is a comment
; Another comment
!: This is also a comment

; More comments
	; Indented comment

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour
Style: Default,Arial,20,&Hffffff
";

    let script = Script::parse(only_comments).expect("Script parsing should work");

    // Should handle section with only comments
    assert_ne!(script.sections().len(), 0);
}

/// Test event lines with unusual spacing and formatting
#[test]
fn test_event_spacing_variations() {
    let spacing_variations = r"
[Events]
Format: Layer, Start, End, Style, Text
Dialogue:0,0:00:00.00,0:00:05.00,Default,No spaces after colon
Dialogue:   0   ,   0:00:05.00   ,   0:00:10.00   ,   Default   ,   Lots of spaces
Dialogue:	0	,	0:00:10.00	,	0:00:15.00	,	Default	,	Tabs everywhere
Dialogue: 0 , 0:00:15.00 , 0:00:20.00 , Default , Mixed   spacing	patterns
Comment:0,0:00:20.00,0:00:25.00,Default,Minimal spacing
";

    let script = Script::parse(spacing_variations).expect("Script parsing should work");

    // Should handle various spacing patterns
    assert_ne!(script.sections().len(), 0);
}

/// The text of the first event of `script`.
fn first_text<'a>(script: &Script<'a>) -> &'a str {
    let first = script.sections().iter().find_map(|section| match section {
        Section::Events(events) => events.first(),
        _ => None,
    });
    first.map_or("", |event: &Event<'a>| event.text)
}

/// The spaces before a text belong to it. Of those after it only the ones
/// libass drops go, so an ideographic or no-break space stays. Other fields are
/// trimmed, but the end of a style's name is a part of it.
#[test]
fn test_spaces_around_the_text() {
    for (written, text) in [
        ("  Two before", "  Two before"),
        ("\tTab before", "\tTab before"),
        ("Two after  ", "Two after"),
        ("Tab after\t \r", "Tab after"),
        ("\u{3000}Wide\u{3000}", "\u{3000}Wide\u{3000}"),
        ("\u{a0}No break\u{a0} ", "\u{a0}No break\u{a0}"),
        ("   ", ""),
    ] {
        let line = format!("Dialogue: 0 , 0:00:00.00,0:00:05.00, Default ,,0,0,0,,{written}");
        let source = format!("[Script Info]\nTitle: Spaces\n\n[Events]\n{line}\n");
        let script = Script::parse(&source).expect("the script should parse");
        assert_eq!(first_text(&script), text, "in a script: {written:?}");

        let event = script
            .parse_event_line_with_context(&line, 1)
            .expect("the line should parse");
        assert_eq!(event.text, text, "on its own: {written:?}");
        assert_eq!((event.layer, event.style), ("0", "Default "));
    }
}
