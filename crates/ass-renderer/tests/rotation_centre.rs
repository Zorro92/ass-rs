//! Without `\org`, libass rotates an event about its alignment point: the
//! `\pos` point of a positioned event, otherwise the matching corner or edge
//! centre of the event's box (`calculate_rotation_params`).
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// A 100 by 50 box.
const BOX: &str = r"\p1}m 0 0 l 100 0 100 50 0 50{\p0";

/// Render `tags` and the box at 640x360, borderless, with margins of 10.
fn render(tags: &str) -> Vec<u8> {
    let text = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{tags}{BOX}}}\n"
    );
    let script = Script::parse(&text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    renderer
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

fn alpha(frame: &[u8], x: usize, y: usize) -> u8 {
    frame[4 * (y * W + x) + 3]
}

#[test]
fn a_positioned_event_turns_about_its_pos_point() {
    let frame = render(r"\an7\pos(100,100)\frz90");
    assert_eq!(
        alpha(&frame, 125, 50),
        255,
        "swung up from the top-left corner"
    );
    assert_eq!(alpha(&frame, 150, 140), 0, "not turned about its centre");
}

#[test]
fn an_unpositioned_event_turns_about_its_alignment_point() {
    let frame = render(r"\an2\frz180");
    assert_eq!(
        alpha(&frame, 320, 355),
        255,
        "flipped below the bottom edge"
    );
    assert_eq!(alpha(&frame, 320, 320), 0, "not turned in place");
}

#[test]
fn org_still_sets_the_centre() {
    let frame = render(r"\an7\pos(100,100)\org(150,125)\frz90");
    assert_eq!(alpha(&frame, 150, 150), 255, "turned about the box centre");
    assert_eq!(alpha(&frame, 125, 50), 0);
}
