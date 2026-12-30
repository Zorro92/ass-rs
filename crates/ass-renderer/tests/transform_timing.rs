//! The progress of a `\t` at a moment, as in libass (`ass_parse_tags`):
//! `((now - start) / (end - start)) ^ accel`, 0 before the start and 1 from
//! the end on.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render an event of ten seconds with `tags` at `time_cs`.
fn render(tags: &str, time_cs: u32) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,80,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,3,2,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\pos(320,180){tags}}}Turn\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(640, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, time_cs).expect("render");
    frame.data().to_vec()
}

/// Require `\t(params\frz90)` at `time_cs` to look like the `turned` part of
/// a quarter turn.
fn assert_turned(params: &str, time_cs: u32, turned: f64) {
    let animated = render(&format!(r"\t({params}\frz90)"), time_cs);
    let angle = 90.0 * turned as f32;
    let still = render(&format!(r"\frz{angle}"), time_cs);
    assert!(
        animated
            .iter()
            .zip(&still)
            .all(|(a, b)| a.abs_diff(*b) <= 2),
        r"\t({params}...) at {time_cs} cs is not turned by {angle} degrees"
    );
}

#[test]
fn an_animation_runs_between_its_times() {
    for (time_cs, turned) in [(0, 0.0), (20, 0.0), (45, 0.25), (70, 0.5), (120, 1.0)] {
        assert_turned("200,1200,", time_cs, turned);
    }
}

#[test]
fn the_acceleration_is_an_exponent() {
    for (accel, turned) in [("0.5", 0.5_f64.sqrt()), ("2", 0.25), ("3", 0.125)] {
        assert_turned(&format!("0,1000,{accel},"), 50, turned);
    }
}

/// A single number is the acceleration, however large, and the animation
/// takes the whole event.
#[test]
fn a_single_number_is_the_acceleration() {
    assert_turned("2,", 500, 0.25);
    assert_turned("20,", 900, 0.9_f64.powi(20));
    assert_turned("", 500, 0.5);
}

#[test]
fn an_animation_that_ends_as_it_starts_is_done_at_once() {
    assert_turned("500,500,", 49, 0.0);
    assert_turned("500,500,", 50, 1.0);
}

#[test]
fn an_animation_can_start_before_its_event() {
    assert_turned("-1000,1000,", 0, 0.5);
    assert_turned("-1000,-500,", 0, 1.0);
}

/// Numbers end at the first character that cannot belong to them, and empty
/// ones are left out.
#[test]
fn the_numbers_are_read_like_c_reads_them() {
    assert_turned("0.9,1000.9,", 50, 0.5);
    assert_turned("0ms, 1000ms, 2x,", 50, 0.25);
    assert_turned(",0,1000,", 50, 0.5);
}

#[test]
fn an_animation_with_more_numbers_than_three_does_nothing() {
    assert_turned("0,1000,1,1,", 50, 0.0);
}

#[test]
fn the_closing_parenthesis_can_be_missing() {
    assert!(render(r"\t(0,1000,\frz90", 50) == render(r"\frz45", 50));
}
