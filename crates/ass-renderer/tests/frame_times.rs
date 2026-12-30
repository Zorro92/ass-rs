//! Frames can be drawn for any millisecond, as a video needs.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use std::time::Duration;

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{Frame, RenderContext, Renderer};
use ass_renderer::FrameTime;

/// A box that moves a pixel per millisecond while the event is shown, from
/// 1.00 s to 1.40 s.
const SCRIPT: &str = "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.00,0:00:01.40,Default,,0,0,0,,{\\an7\\bord0\\shad0\\move(0,100,400,100)\\p1}m 0 0 l 50 0 50 50 0 50\n";

/// The left edge of the box, if there is one. In libass its first
/// column has coverage 253 followed by fully covered columns.
fn left_edge(frame: &Frame) -> Option<usize> {
    let row = &frame.data()[4 * 640 * 120..4 * 640 * 121];
    let edge = row.chunks_exact(4).position(|pixel| pixel[3] == 253)?;
    assert_eq!(row[4 * (edge + 1) + 3], 255);
    Some(edge)
}

#[test]
fn movement_follows_the_millisecond() {
    let script = Script::parse(SCRIPT).expect("parse");
    let context = RenderContext::new(640, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let mut edge_at = |time: FrameTime| {
        let frame = renderer.render_frame(&script, time).expect("render");
        assert_eq!(frame.time(), time);
        left_edge(&frame)
    };
    for (ms, edge) in [
        (999, None),
        (1000, Some(0)),
        (1007, Some(7)),
        (1399, Some(399)),
        (1400, None),
    ] {
        assert_eq!(edge_at(FrameTime::from_ms(ms)), edge, "{ms} ms");
        assert_eq!(edge_at(Duration::from_millis(ms).into()), edge, "{ms} ms");
    }
}

#[test]
fn a_plain_number_counts_centiseconds() {
    let script = Script::parse(SCRIPT).expect("parse");
    let context = RenderContext::new(640, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 120).expect("render");
    assert_eq!((frame.timestamp(), left_edge(&frame)), (120, Some(200)));
    let next = Duration::from_millis(1203);
    let bitmaps = renderer.render_frame_bitmaps(&script, next);
    assert_eq!(bitmaps.expect("render").len(), 1);
    let frame = renderer.render_frame_incremental(&script, next, &frame);
    assert!(frame.is_ok());
}
