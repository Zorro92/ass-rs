//! A frame made from the one before it is the frame that is drawn from scratch.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{Frame, RenderContext, Renderer};
use ass_renderer::FrameTime;

/// A box that stands still up to 1.00 s, one next to it from 0.50 s, and one
/// that moves from 1.50 s to 2.00 s.
const SCRIPT: &str = "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:01.00,Default,,0,0,0,,{\\an7\\bord0\\shad0\\pos(40,40)\\p1}m 0 0 l 50 0 50 50 0 50\nDialogue: 0,0:00:00.50,0:00:01.00,Default,,0,0,0,,{\\an7\\bord0\\shad0\\pos(60,60)\\1a&H80&\\p1}m 0 0 l 50 0 50 50 0 50\nDialogue: 0,0:00:01.50,0:00:02.00,Default,,0,0,0,,{\\an7\\bord0\\shad0\\move(40,40,240,40)\\p1}m 0 0 l 50 0 50 50 0 50\n";

fn renderer(width: u32, height: u32) -> Renderer {
    let context = RenderContext::new(width, height);
    Renderer::new(BackendType::Software, context).expect("renderer")
}

fn drawn(renderer: &mut Renderer, ms: u64) -> Frame {
    let script = Script::parse(SCRIPT).expect("parse");
    let time = FrameTime::from_ms(ms);
    renderer.render_frame(&script, time).expect("render")
}

/// The frame at `ms` made from the one at `before`.
fn continued(renderer: &mut Renderer, ms: u64, before: &Frame) -> Frame {
    let script = Script::parse(SCRIPT).expect("parse");
    let time = FrameTime::from_ms(ms);
    let frame = renderer.render_frame_incremental(&script, time, before);
    frame.expect("render")
}

#[test]
fn a_frame_from_the_last_one_shows_what_a_new_one_does() {
    let mut renderer = renderer(640, 360);
    for (before, ms) in [
        (100, 200),
        (200, 700),
        (700, 200),
        (700, 1000),
        (700, 1600),
        (1600, 1605),
        (1605, 2000),
        (2000, 2100),
        (2100, 100),
    ] {
        let last = drawn(&mut renderer, before);
        let frame = continued(&mut renderer, ms, &last);
        let new = drawn(&mut renderer, ms);
        assert_eq!(frame.time(), FrameTime::from_ms(ms), "{before} to {ms} ms");
        assert!(frame.data() == new.data(), "{before} to {ms} ms");
    }
}

#[test]
fn a_frame_of_another_size_is_not_used() {
    let small = drawn(&mut renderer(320, 180), 100);
    let mut renderer = renderer(640, 360);
    let frame = continued(&mut renderer, 200, &small);
    assert_eq!((frame.width(), frame.height()), (640, 360));
    assert!(frame.data() == drawn(&mut renderer, 200).data());
}
