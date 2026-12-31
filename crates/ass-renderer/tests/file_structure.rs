//! Scripts whose sections and lines are not arranged like those of most
//! programs are read as libass reads them.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const INFO: &str = "[Script Info]\nScriptType: v4.00+\nPlayResX: 320\nPlayResY: 180\n";
const STYLES: &str = "[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,30,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,1\n";
const EVENTS: &str =
    "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
const FIRST: &str = "Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,First\n";
const SECOND: &str = "Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{\\an8}Second\n";

/// The frame that shows the events of the script made of `parts`.
fn frame(parts: &[&str]) -> Vec<u8> {
    let source = parts.concat();
    let script = Script::parse(&source).expect("parse");
    let context = RenderContext::new(320, 180);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("frame");
    frame.data().to_vec()
}

/// Whether the script made of `parts` looks like the plain one with `events`.
fn is_plain(parts: &[&str], events: &[&str]) -> bool {
    let plain = [&[INFO, STYLES, EVENTS], events].concat();
    let (plain, other) = (frame(&plain), frame(parts));
    assert!(plain.iter().any(|&value| value > 0), "nothing is drawn");
    plain == other
}

#[test]
fn events_of_every_section_are_shown() {
    let parts = [INFO, STYLES, EVENTS, FIRST, "\n", EVENTS, SECOND];
    assert!(is_plain(&parts, &[FIRST, SECOND]));
}

#[test]
fn the_last_value_of_a_header_counts() {
    let start = "[Script Info]\nPlayResX: 640\nPlayResY: 1\nWrapStyle: 2 (none)\nLanguage: de\n";
    let rest = INFO.replace("[Script Info]\n", "");
    let twice = [start, &rest, STYLES, EVENTS, FIRST];
    assert!(is_plain(&twice, &[FIRST]));
    let later = [start, STYLES, EVENTS, FIRST, INFO];
    assert!(is_plain(&later, &[FIRST]));
    let empty = [INFO, STYLES, EVENTS, FIRST, "[Script Info]\nTitle: none\n"];
    assert!(is_plain(&empty, &[FIRST]));
}

#[test]
fn the_wrap_style_is_the_number_at_its_start() {
    let long =
        "Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{\\an1}Words that go on and on and on\n";
    let script = |value: &str| {
        let info = format!("{INFO}WrapStyle: {value}\n");
        frame(&[&info, STYLES, EVENTS, long])
    };
    let (smart, none) = (script("0"), script("2"));
    assert!(smart != none, "the line is not wrapped");
    assert!(script("2 (none)") == none);
    assert!(script("258") == smart);
}

#[test]
fn section_names_can_be_in_any_case() {
    let lower = |part: &str| {
        let (header, rest) = part.split_once('\n').expect("header");
        format!("{}\n{rest}", header.to_lowercase())
    };
    let parts = [INFO, STYLES, EVENTS].map(lower);
    assert!(is_plain(
        &[&parts[0], &parts[1], &parts[2], FIRST],
        &[FIRST]
    ));
    let upper = [INFO, STYLES, "[EVENTS] all\n", FIRST];
    assert!(is_plain(&upper, &[FIRST]));
}

#[test]
fn lines_after_an_unknown_section_header_count() {
    let garbage = "[Aegisub Project Garbage]\nScroll Position: 3\nActive Line: 2\n\n";
    let title = "[Script Info]\nTitle: a\n";
    let settings = INFO.replace("[Script Info]\n", "");
    let parts = [
        title, garbage, &settings, STYLES, garbage, EVENTS, FIRST, garbage, SECOND,
    ];
    assert!(is_plain(&parts, &[FIRST, SECOND]));
}

#[test]
fn lines_can_end_with_a_carriage_return() {
    let parts = [INFO, STYLES, EVENTS, FIRST, SECOND];
    for end in ["\r", "\r\n", "\r\r\n"] {
        let script = parts.concat().replace('\n', end);
        assert!(is_plain(&[&script], &[FIRST, SECOND]), "{end:?}");
    }
}

/// Files that were joined have them in the middle.
#[test]
fn byte_order_marks_before_lines_mean_nothing() {
    let mark = "\u{feff}";
    let parts = [
        mark, mark, INFO, mark, STYLES, mark, EVENTS, FIRST, mark, SECOND,
    ];
    assert!(is_plain(&parts, &[FIRST, SECOND]));
}

/// The fields it doesn't have are 0, but its text is not stretched.
#[test]
fn a_style_line_can_end_early() {
    let short = format!("{STYLES}Style: Short,Arial,24,&H0000FFFF\n");
    let whole = format!(
        "{STYLES}Style: Short,Arial,24,&H0000FFFF,0,0,0,0,0,0,0,100,100,0,0,0,0,0,0,0,0,0,0\n"
    );
    let event = FIRST.replace("Default", "Short");
    let comma = format!("{STYLES}Style: Short,Arial,24,&H0000FFFF,0,0,0,0,0,0,0,\n");
    let [short, whole, comma] =
        [short, whole, comma].map(|styles| frame(&[INFO, &styles, EVENTS, &event]));
    assert!(short == whole);
    assert!(comma == whole);
    assert!(short != frame(&[INFO, STYLES, EVENTS, FIRST]));
}

/// Nor do they take the script's own style `Default` then.
#[test]
fn events_without_a_style_field_have_the_built_in_style() {
    let built_in = STYLES.replace(
        "Default,Arial,30,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,1",
        "Default,Arial,18,&H00FFFFFF,&H00FFFF00,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,2,3,2,20,20,20,0",
    );
    assert!(built_in != STYLES);
    let plain = frame(&[INFO, &built_in, EVENTS, FIRST]);
    for format in ["Start, End, Text", "Start, End, Text, Style"] {
        let events = format!("[Events]\nFormat: {format}\nDialogue: 0:00:00.00,0:00:10.00,First\n");
        assert!(frame(&[INFO, STYLES, &events]) == plain, "{format}");
        let empty = SECOND.replace("Default", "");
        let both = frame(&[INFO, STYLES, &events, EVENTS, &empty]);
        assert!(both == frame(&[INFO, &built_in, EVENTS, FIRST, STYLES, EVENTS, SECOND]));
    }
}

/// A format line says nothing about the styles before it.
#[test]
fn a_style_keeps_the_scale_of_its_own_format() {
    let old = "[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding\nStyle: Old,Arial,24,&H00FFFF,&H0000FF,&H000000,&H000000,0,0,1,2,2,2,10,10,10,0,1\n";
    let event = FIRST.replace("Default", "Old");
    let [before, after] = [[old, STYLES], [STYLES, old]]
        .map(|[first, second]| frame(&[INFO, first, second, EVENTS, &event]));
    assert!(before == after);
    assert!(before.iter().any(|&value| value > 0), "nothing is drawn");
}

/// An event takes the style that its name stands for when it is read. A reset
/// finds every style.
#[test]
fn events_know_only_the_styles_before_them() {
    let sign = STYLES.replace("Default,Arial,30", "Sign,Arial,40");
    let event = FIRST.replace("Default", "Sign");
    let unknown = frame(&[INFO, EVENTS, FIRST]);
    assert!(unknown.iter().any(|&value| value > 0), "nothing is drawn");
    assert!(frame(&[INFO, EVENTS, FIRST, STYLES]) == unknown);
    assert!(frame(&[INFO, EVENTS, &event, STYLES, &sign]) == unknown);
    assert!(is_plain(&[INFO, STYLES, EVENTS, &event, &sign], &[FIRST]));
    assert!(is_plain(&[INFO, EVENTS, STYLES, EVENTS, FIRST], &[FIRST]));
    let first = STYLES.replace("Default,Arial,30", "Sign,Arial,20");
    let twice = [INFO, &first, EVENTS, &event, &sign];
    assert!(frame(&twice) == frame(&[INFO, &first, EVENTS, &event]));
    let reset = event.replace("First", "{\\rSign}First");
    let late = frame(&[INFO, STYLES, EVENTS, &reset, &sign]);
    assert!(late == frame(&[INFO, &sign, EVENTS, &event]));
}

/// libass takes it for the end of the script.
#[test]
fn nothing_counts_after_a_null_character() {
    let cut = FIRST.replace("First", "First\0 and more");
    assert!(is_plain(&[INFO, STYLES, EVENTS, &cut, SECOND], &[FIRST]));
}

#[test]
fn events_in_graphics_count() {
    let parts = [
        INFO,
        STYLES,
        EVENTS,
        FIRST,
        "[Graphics]\nfilename: a.png\n1W&U\n\n",
        SECOND,
    ];
    assert!(is_plain(&parts, &[FIRST, SECOND]));
}

#[test]
fn styles_for_v4_plus_plus_are_left_out() {
    let styles = STYLES
        .replace("[V4+ Styles]", "[V4++ Styles]")
        .replace("Arial,30", "Arial,60");
    let without_styles = frame(&[INFO, EVENTS, FIRST]);
    assert!(without_styles.iter().any(|&value| value > 0));
    assert!(frame(&[INFO, &styles, EVENTS, FIRST]) == without_styles);
}
