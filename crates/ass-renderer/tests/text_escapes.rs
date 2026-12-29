//! Escapes and override blocks in event text are read as libass reads them
//! (`ass_get_next_char`, `parse_events`): a `{` opens a block only when a `}`
//! follows, and the first `}` closes it.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

fn render_event(headers: &str, effect: &str, text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n{headers}\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,{effect},{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("render");
    assert!(
        frame.data().iter().any(|&b| b != 0),
        "{text}: nothing drawn"
    );
    frame.data().to_vec()
}

fn assert_same(headers: &str, left: &str, right: &str) {
    assert!(
        render_event(headers, "", left) == render_event(headers, "", right),
        "{left} differs from {right}"
    );
}

#[test]
fn a_brace_that_is_never_closed_is_text() {
    assert_same("", "H{M", r"{\b0}H{M");
    assert!(render_event("", "", "H{M") != render_event("", "", "HM"));
    assert!(render_event("", "", "H{M") != render_event("", "", "H"));
}

#[test]
fn the_first_closing_brace_ends_a_block() {
    assert_same("", "{a{b}H", "H");
    assert_same("", r"{\fs80{\fs60}H}", r"{\fs60}H}");
}

#[test]
fn a_comment_does_not_split_the_text() {
    assert_same("Kerning: yes", r"{\fs80}A{note}V", r"{\fs80}AV");
}

#[test]
fn a_backslash_at_the_end_is_text() {
    assert_same("", r"H\", r"{\b0}H\");
    assert!(render_event("", "", r"H\") != render_event("", "", "H"));
}
