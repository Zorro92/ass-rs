//! Without `\org`, libass rotates an event about its alignment point: the
//! `\pos` point of a positioned event, otherwise the matching corner or edge
//! centre of the event's box (`calculate_rotation_params`). A run with a
//! shadow turns about a point that lies the shadow's offset up and to the left
//! of that.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// A 100 by 50 box.
const BOX: &str = r"\p1}m 0 0 l 100 0 100 50 0 50{\p0";

/// Render `tags` and the box at 640x360, borderless, with margins of 10.
fn render(tags: &str) -> Vec<u8> {
    render_events(&[tags])
}

/// Render one event per item of `events`, each its tags and the box.
fn render_events(events: &[&str]) -> Vec<u8> {
    let mut text = String::from(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
    );
    for tags in events {
        text += &format!("Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{tags}{BOX}}}\n");
    }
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

/// White, the fill colour: the shadow is black.
fn is_fill(frame: &[u8], x: usize, y: usize) -> bool {
    frame[4 * (y * W + x)..][..4] == [255; 4]
}

/// The 100 by 50 box at (200, 150) turns about (180, 130) to
/// (200, 10)..(250, 110).
#[test]
fn a_shadow_moves_the_centre() {
    for tags in [
        r"\an7\pos(200,150)\shad20\frz90",
        r"\an7\pos(200,150)\shad20\org(200,150)\frz90",
    ] {
        let frame = render(tags);
        assert!(is_fill(&frame, 210, 15), "{tags}: top end");
        assert!(is_fill(&frame, 210, 105), "{tags}: bottom end");
        assert_eq!(alpha(&frame, 210, 140), 0, "{tags}: turned about \\pos");
    }
}

/// The first box turns about (200, 150), the second about (180, 130).
#[test]
fn each_run_turns_about_its_own_shadowed_centre() {
    let frame = render(r"\an7\pos(200,150)\frz180\p1}m 0 0 l 100 0 100 50 0 50{\shad20");
    assert!(is_fill(&frame, 105, 105) && is_fill(&frame, 195, 145));
    assert!(is_fill(&frame, 5, 65) && is_fill(&frame, 55, 105));
    assert_eq!(alpha(&frame, 50, 145), 0, "turned about \\pos");
}

#[test]
fn a_perspective_turn_uses_the_shadowed_centre() {
    let frame = render(r"\an7\pos(200,150)\shad20\fry180");
    assert!(is_fill(&frame, 65, 155) && is_fill(&frame, 155, 195));
    assert_eq!(alpha(&frame, 190, 160), 0, "turned about \\pos");
}

/// The columns with ink in them.
fn columns(frame: &[u8]) -> (usize, usize) {
    let ink = || (0..W).filter(|&x| (0..360).any(|y| alpha(frame, x, y) > 127));
    (ink().min().expect("ink"), ink().max().expect("ink"))
}

/// The text is seen from behind on the other side of the frame's middle.
#[test]
fn a_perspective_turn_of_stretched_text_keeps_the_centre() {
    let text = |tags: &str| {
        let frame = render(&format!(r"\an5\pos(320,180)\fscx200{tags}}}HOH{{\1a&HFF&"));
        columns(&frame)
    };
    let ((left, right), (l, r)) = (text(""), text(r"\fry180"));
    assert!((left + r).abs_diff(W - 1) <= 1, "{left} {r}");
    assert!((right + l).abs_diff(W - 1) <= 1, "{right} {l}");
}

/// Both boxes turn about (150, 125), though only the second one has the tag.
#[test]
fn org_holds_for_the_whole_event_and_the_first_one_wins() {
    let frame =
        render(r"\an7\pos(100,100)\frz90\p1}m 0 0 l 100 0 100 50 0 50{\org(150,125)\org(0,0)");
    assert_eq!(alpha(&frame, 130, 170), 255, "first box");
    assert_eq!(alpha(&frame, 130, 5), 255, "second box");
    assert_eq!(alpha(&frame, 110, 50), 0, "turned about \\pos");
}

#[test]
fn an_event_with_org_does_not_stack() {
    let boxed = r"\an2\org(0,0)";
    let mut twice = render(boxed);
    for byte in &mut twice {
        *byte = match *byte {
            0 => 0,
            2 => 4,
            253 | 255 => 255,
            other => panic!("unexpected box coverage {other}"),
        };
    }
    assert!(render_events(&[boxed, boxed]) == twice);
    assert!(render_events(&[r"\an2", r"\an2"]) != render(r"\an2"));
}

/// The second box stacks 50 px below the first and turns about (320, 60).
#[test]
fn the_centre_moves_with_an_event_that_stacks() {
    let frame = render_events(&[r"\an8", r"\an8\frz90"]);
    assert_eq!(alpha(&frame, 340, 100), 255, "end of the turned box");
    assert_eq!(
        alpha(&frame, 400, 30),
        0,
        "turned about the unstacked place"
    );
}

/// Empty lines count for the height of the event's box, and the spaces of a
/// line without anything else do not count for its width.
#[test]
fn lines_without_text_belong_to_the_box() {
    for line in ["", "                    "] {
        let own = render(&format!(r"\an8\frz-30}}{line}\N{{"));
        let named = render(&format!(r"\an8\org(320,10)\frz-30}}{line}\N{{"));
        assert!(own.iter().any(|&b| b != 0), "{line:?}: nothing drawn");
        assert!(own == named, "{line:?}: another centre");
    }
}
