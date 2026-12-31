//! Blurred text and borderless drawings reuse their cached masks across
//! frames that only change their colours (a fade, a colour `\t`, karaoke
//! progress) or their clip; a frame drawn from the cache must match the same
//! frame drawn from scratch.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::{coverage::RenderBitmap, BackendType};
use ass_renderer::renderer::{RenderContext, Renderer};
use std::sync::Arc;

fn script(text: &str) -> String {
    format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,2,2,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    )
}

/// The frame of each `(line, time)`, rendered in order on one fresh thread
/// by one new renderer, so the caches start empty.
fn frames_of(lines: &[(&str, u32)]) -> Vec<Vec<u8>> {
    let jobs: Vec<(String, u32)> = lines
        .iter()
        .map(|&(text, time)| (script(text), time))
        .collect();
    std::thread::spawn(move || {
        let mut renderer =
            Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
        jobs.iter()
            .map(|(source, time)| {
                let script = Script::parse(source).expect("parse");
                renderer
                    .render_frame(&script, *time)
                    .expect("render")
                    .data()
                    .to_vec()
            })
            .collect()
    })
    .join()
    .expect("render thread")
}

/// The masks must not outlive the renderer: a player closes a video and expects
/// its memory back. It keeps them for the last frame and for others with the same
/// text.
#[test]
fn masks_are_freed_with_the_renderer() {
    let source = script(r"{\pos(320,180)\shad0\blur2}Freed");
    let script = Script::parse(&source).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    let bitmaps = renderer.render_frame_bitmaps(&script, 50).expect("render");
    let users = |bitmap: &RenderBitmap| match bitmap {
        RenderBitmap::Coverage { coverage, .. } => Arc::strong_count(coverage),
        RenderBitmap::Rgba { pixels, .. } => Arc::strong_count(pixels),
    };
    let again = renderer.render_frame_bitmaps(&script, 51).expect("render");
    assert!(users(&bitmaps[0]) > 3, "the renderer keeps the mask");
    drop((renderer, again));
    assert!(bitmaps.iter().all(|bitmap| users(bitmap) == 1));
}

/// The frame at each of `times_cs` of one line.
fn frames(text: &str, times_cs: &[u32]) -> Vec<Vec<u8>> {
    let lines: Vec<(&str, u32)> = times_cs.iter().map(|&time| (text, time)).collect();
    frames_of(&lines)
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

#[test]
fn an_animated_blur_matches_a_fresh_render() {
    for text in [
        r"\blur0\t(0,1000,\blur8)}Soft",
        r"\bord0\blur1\t(0,1000,\blur5)}Soft",
        r"\bord0\shad0\be1\t(0,1000,\be9)}Soft",
        r"\be2\blur3\t(0,1000,\be0\blur0)}Soft",
        r"\fscx6000\fscy6000\blur2\t(0,1000,\blur20)}I",
    ] {
        let text = format!(r"{{\pos(320,180){text}");
        assert_cached_frame_matches(&text, 20, 70);
        assert_cached_frame_matches(&text, 70, 100);
    }
}

/// Render `first` and then `second` on one thread, and `second` alone on
/// another, and require the two `second` frames to be equal.
fn assert_second_line_matches(first: &str, second: &str) {
    let warm = frames_of(&[(first, 50), (second, 50)]);
    let cold = frames_of(&[(second, 50)]);
    assert_ne!(warm[0], warm[1], "the frames should differ");
    assert!(
        warm[1] == cold[0],
        "{second}: cached frame differs from a fresh one"
    );
}

#[test]
fn a_recoloured_blurred_drawing_matches_a_fresh_render() {
    let shape = r"\p1}m 0 0 l 200 0 200 120 0 120{\p0}";
    assert_second_line_matches(
        &format!(r"{{\an7\pos(100,80)\blur4\1c&H0000FF&{shape}"),
        &format!(r"{{\an7\pos(100,80)\blur4\1c&HFF8000&\1a&H60&{shape}"),
    );
}

#[test]
fn a_recoloured_clipped_drawing_matches_a_fresh_render() {
    let shape = r"\p1}m 0 0 b 100 0 200 50 200 120 l 0 120{\p0}";
    assert_second_line_matches(
        &format!(r"{{\an7\pos(100,80)\clip(150,100,400,300){shape}"),
        &format!(r"{{\an7\pos(100,80)\iclip(150,100,400,300)\1c&H00FF00&{shape}"),
    );
}

#[test]
fn a_fading_bordered_drawing_matches_a_fresh_render() {
    assert_cached_frame_matches(
        r"{\an7\pos(100,80)\bord4\shad3\fad(1000,0)\p1}m 0 0 l 200 0 200 120 0 120{\p0}",
        20,
        60,
    );
}

#[test]
fn a_fading_blurred_drawing_matches_a_fresh_render() {
    assert_cached_frame_matches(
        r"{\an7\pos(100,80)\blur3\bord2\fad(1000,0)\p1}m 0 0 b 100 0 200 50 200 120 l 0 120{\p0}",
        20,
        60,
    );
}
