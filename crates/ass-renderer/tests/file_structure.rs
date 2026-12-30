//! Scripts whose sections and lines are not arranged like those of most
//! programs are read as libass reads them.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const INFO: &str = "[Script Info]\nScriptType: v4.00+\nPlayResX: 320\nPlayResY: 180\n";
const STYLES: &str = "[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,30,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,1\n";
const EVENTS: &str =
    "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
const FIRST: &str = "Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,First\n";
const SECOND: &str = "Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{\\an8}Second\n";

/// The frame that shows the events of the script made of `parts`.
fn frame(parts: &[&str]) -> Vec<u8> {
    let source = parts.concat();
    let script = Script::parse(&source).expect("parse");
    let context = RenderContext::new(320, 180);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("frame");
    frame.data().to_vec()
}

/// Whether the script made of `parts` looks like the plain one with `events`.
fn is_plain(parts: &[&str], events: &[&str]) -> bool {
    let plain = [&[INFO, STYLES, EVENTS], events].concat();
    let (plain, other) = (frame(&plain), frame(parts));
    assert!(plain.iter().any(|&value| value > 0), "nothing is drawn");
    plain == other
}

#[test]
fn events_of_every_section_are_shown() {
    let parts = [INFO, STYLES, EVENTS, FIRST, "\n", EVENTS, SECOND];
    assert!(is_plain(&parts, &[FIRST, SECOND]));
}
