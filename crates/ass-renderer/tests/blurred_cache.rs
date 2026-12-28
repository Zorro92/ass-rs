//! Blurred text reuses its cached masks across frames that only change its
//! colours (a fade, a colour `\t`, karaoke progress) or its clip; a frame
//! drawn from the cache must match the same frame drawn from scratch.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

fn script(text: &str) -> String {
    format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,2,2,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    )
}

/// The frame at each of `times_cs`, rendered in order on one fresh thread
/// (so the caches start empty) by one renderer.
fn frames(text: &str, times_cs: &[u32]) -> Vec<Vec<u8>> {
    let source = script(text);
    let times = times_cs.to_vec();
    std::thread::spawn(move || {
        let script = Script::parse(&source).expect("parse");
        let mut renderer =
            Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
        times
            .iter()
            .map(|&time| {
                renderer
                    .render_frame(&script, time)
                    .expect("render")
                    .data()
                    .to_vec()
            })
            .collect()
    })
    .join()
    .expect("render thread")
}

/// Render `text` at `first` and then `second` on one thread, and at `second`
/// alone on another, and require the two `second` frames to be equal and to
/// differ from the `first` one.
fn assert_cached_frame_matches(text: &str, first: u32, second: u32) {
    let warm = frames(text, &[first, second]);
    let cold = frames(text, &[second]);
    assert_ne!(warm[0], warm[1], "{text}: the frames should differ");
    assert!(
        warm[1] == cold[0],
        "{text}: cached frame differs from a fresh one"
    );
}

#[test]
fn a_fading_blurred_line_matches_a_fresh_render() {
    assert_cached_frame_matches(r"{\pos(320,180)\blur3\fad(1000,0)}Fade", 20, 60);
}

#[test]
fn a_colour_animated_blurred_line_matches_a_fresh_render() {
    assert_cached_frame_matches(
        r"{\pos(320,180)\blur2\bord3\shad4\t(0,1000,\1c&H0000FF&\3c&HFF0000&\4c&H00FF00&)}Tint",
        20,
        70,
    );
}

#[test]
fn a_blurred_karaoke_sweep_matches_a_fresh_render() {
    assert_cached_frame_matches(r"{\pos(320,180)\blur2\kf100}Sweep", 20, 70);
}

#[test]
fn a_clipped_fading_blurred_line_matches_a_fresh_render() {
    assert_cached_frame_matches(
        r"{\pos(320,180)\blur2\fad(1000,0)\clip(0,150,640,190)}Clip",
        20,
        60,
    );
}
