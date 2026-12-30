//! Lines are lined up at whole 64ths of a pixel in the room between the
//! margins, and a half goes to the even one, as libass computes it in double
//! precision.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::{Event, Script, Section};
use ass_renderer::pipeline::{IntermediateLayer, Pipeline, SoftwarePipeline};
use ass_renderer::renderer::RenderContext;

const MARGIN: f64 = 40.0;

/// Frame widths, their pixels' aspect ratios, and `PlayResX`.
const FRAMES: [(u32, f32, u32); 4] = [
    (1920, 1.0, 1280),
    (960, 1.2, 1280),
    (1280, 0.8, 1280),
    (1280, 1.0, 1920),
];

/// Where `text` starts at numpad `alignment` in a frame of [`FRAMES`], in
/// square pixels.
fn start(text: &str, alignment: u8, (width, aspect, play_res_x): (u32, f32, u32)) -> f64 {
    let script = format!(
        "[Script Info]\nPlayResX: {play_res_x}\nPlayResY: 720\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,47,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,{alignment},{MARGIN},{MARGIN},0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut pipeline = SoftwarePipeline::default();
    pipeline.prepare_script(&script, None).expect("prepare");
    let events: Vec<&Event> = script
        .sections()
        .iter()
        .filter_map(|section| match section {
            Section::Events(events) => Some(events),
            _ => None,
        })
        .flatten()
        .collect();
    let mut context = RenderContext::new(width, 720);
    context.set_pixel_aspect_ratio(aspect);
    let layers = pipeline
        .process_events(&events, 100.into(), &context)
        .expect("process");
    match layers.first() {
        Some(IntermediateLayer::Text(text)) => text.x,
        _ => panic!("a text run"),
    }
}

#[test]
fn centred_lines_start_at_the_nearest_64th() {
    for frame in FRAMES {
        let (width, aspect, play_res_x) = frame;
        let play_res_x = f64::from(play_res_x);
        let column = |x: f64| x * f64::from(width) / f64::from(aspect) / play_res_x;
        let left = column(MARGIN);
        let room = column(play_res_x - MARGIN) - left;
        for text in ["mixing", "end.", "Hello", "world", "Quick", "It's", "Wavy"] {
            let rest = (start(text, 3, frame) - left) * 64.0;
            let line = ((room * 64.0) - rest).round();
            let expected = (((room * 64.0) - line) / 2.0).round_ties_even();
            let centred = (start(text, 2, frame) - left) * 64.0;
            assert!(
                (centred - expected).abs() < 0.1,
                "{text} in {frame:?}: {centred}, expected {expected}"
            );
        }
    }
}
