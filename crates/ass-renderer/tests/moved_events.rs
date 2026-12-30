//! An event that makes room for another one is cut to the frame and to its
//! clips where it would be without the other, and then moved, as in libass
//! (`shift_event`).
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const BAR: &str = r"{\p1}m 0 0 l 100 0 100 40 0 40";

/// The rows of a 640x360 frame that have red ink when a white bar of 40 rows
/// is at the bottom and a red one with these `tags` is moved up for it.
fn red_rows(tags: &str) -> Vec<usize> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H00FFFFFF,&H000000FF,&H000000FF,0,0,0,0,100,100,0,0,1,0,0,2,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{BAR}\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\c&H0000FF&{tags}}}{BAR}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("render");
    let rows = frame.data().chunks_exact(640 * 4);
    let is_red = |pixel: &[u8]| pixel[0] > 200 && pixel[1] < 50 && pixel[3] > 200;
    let has_red = |row: &[u8]| row.chunks_exact(4).any(is_red);
    let rows = rows.enumerate().filter(|(_, row)| has_red(row));
    rows.map(|(index, _)| index).collect()
}

fn rows(range: std::ops::Range<usize>) -> Vec<usize> {
    range.collect()
}

#[test]
fn an_event_moves_up_for_another() {
    assert_eq!(red_rows(""), rows(280..320));
}

#[test]
fn a_clip_moves_with_its_event() {
    assert_eq!(red_rows(r"\clip(0,330,640,350)"), rows(290..310));
    assert_eq!(
        red_rows(r"\iclip(0,330,640,350)"),
        [rows(280..290), rows(310..320)].concat()
    );
    let shape = r"\clip(m 0 330 l 640 330 640 350 0 350)";
    assert_eq!(red_rows(shape), rows(290..310));
    assert_eq!(red_rows(r"\clip(0,290,640,310)"), rows(0..0));
}

#[test]
fn what_is_outside_the_frame_does_not_move_in() {
    assert_eq!(red_rows(r"\yshad30"), rows(280..320));
}
