//! Event times are read with C's `sscanf`, as in libass.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// The columns that a square drawn from `start` to `end` with `tags` covers in
/// the frame at `time_cs`, or `None` when it is not shown.
fn columns(start: &str, end: &str, tags: &str, time_cs: u32) -> Option<(usize, usize)> {
    let script = format!(
        "[Script Info]\nPlayResX: 100\nPlayResY: 20\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,{start},{end},Default,,0,0,0,,{{\\an7\\bord0\\shad0\\p1{tags}}}m 0 0 l 10 0 10 10 0 10\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(100, 20);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, time_cs).expect("render");
    let row = frame.data()[..400].chunks(4);
    let shown = row.enumerate().filter(|(_, pixel)| pixel[3] > 0);
    let columns: Vec<_> = shown.map(|(column, _)| column).collect();
    Some((*columns.first()?, columns.last()? + 1))
}

#[test]
fn minutes_and_seconds_may_pass_59() {
    let at = |end, time| columns("0:00:00.00", end, r"\pos(0,0)", time).is_some();
    assert!(at("0:00:60.00", 5999) && !at("0:00:60.00", 6000));
    assert!(at("0:75:00.00", 449_999) && !at("0:75:00.00", 450_000));
    assert!(at("99:99:99.99", 500));
}

#[test]
fn a_time_without_hundredths_is_the_start_of_the_script() {
    let is_shown = |start, end| columns(start, end, r"\pos(0,0)", 50).is_some();
    assert!(!is_shown("0:00:00.00", "0:00:09"));
    assert!(is_shown("0:00:07", "0:00:09.00"));
}

#[test]
fn an_event_can_start_before_the_script() {
    let moved = r"\move(0,0,60,0,0,6000)";
    assert_eq!(
        columns("0:00:-3.00", "0:00:09.00", moved, 100),
        Some((40, 50))
    );
    assert_eq!(
        columns("0:00:-3.00", "0:00:03.00", r"\move(0,0,60,0)", 0),
        Some((30, 40))
    );
}
