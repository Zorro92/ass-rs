//! Spaces at the ends of a line take no room, as in libass
//! (`trim_whitespace`): the line aligns on its visible part. `\h` is a hard
//! space and keeps its room.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

fn render(text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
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

fn assert_same(left: &str, right: &str) {
    assert!(render(left) == render(right), "{left} differs from {right}");
}

#[test]
fn spaces_at_the_ends_of_a_line_take_no_room() {
    assert_same(r"{\an7}  H", r"{\an7}H");
    assert_same(r"{\an9}H  ", r"{\an9}H");
    assert_same(r"{\an8} H   ", r"{\an8}H");
}

#[test]
fn spaces_around_a_line_break_take_no_room() {
    assert_same(r"{\an8}HHH  \N  H", r"{\an8}HHH\NH");
}

#[test]
fn trimming_goes_on_through_tags() {
    assert_same(r"{\an8} {\fs80} {\fs40}H {\fs80} ", r"{\an8}{\fs40}H");
}

#[test]
fn hard_spaces_and_inner_spaces_keep_their_room() {
    for (left, right) in [(r"{\an7}\hH", r"{\an7}H"), (r"{\an7}H H", r"{\an7}HH")] {
        assert!(render(left) != render(right), "{left} equals {right}");
    }
}

#[test]
fn a_line_of_spaces_draws_nothing() {
    assert_same(r"{\an7}H\N{\u1\s1}  \N{\u0\s0}H", r"{\an7}H\N  \NH");
}

/// A line of spaces is as tall as its font, not half of it like an empty one.
#[test]
fn a_line_of_spaces_is_a_full_line_high() {
    assert_same(r"{\an7}H\N  \NH", r"{\an7}H\N\h\NH");
}
