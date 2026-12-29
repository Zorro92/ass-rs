//! The script's `Language` header reaches the text it is about.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::{Event, Script, Section};
use ass_renderer::pipeline::{IntermediateLayer, Pipeline, SoftwarePipeline};
use ass_renderer::renderer::RenderContext;

/// The languages of the runs in a script with `header`, which `pipeline` is
/// given.
fn languages(pipeline: &mut SoftwarePipeline, header: &str) -> Vec<Option<[u8; 2]>> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n{header}\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,plain {{\\i1}}slanted\n"
    );
    let script = Script::parse(&script).expect("parse");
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
    let context = RenderContext::new(640, 360);
    let layers = pipeline
        .process_events(&events, 100.into(), &context)
        .expect("process");
    layers
        .iter()
        .filter_map(|layer| match layer {
            IntermediateLayer::Text(text) => Some(text.language),
            _ => None,
        })
        .collect()
}

#[test]
fn text_is_in_the_language_of_its_script() {
    let mut pipeline = SoftwarePipeline::default();
    let ja = Some(*b"ja");
    assert_eq!(languages(&mut pipeline, "Language: ja"), [ja, ja]);
    assert_eq!(languages(&mut pipeline, "Language: ja-JP"), [ja, ja]);
    assert_eq!(languages(&mut pipeline, ""), [None, None]);
}
