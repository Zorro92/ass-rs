//! A renderer returns its last frame again while nothing on it changes. What
//! it returns must always be what a new renderer draws.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const SCRIPT: &str = "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,2,2,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,Subtitle\n";

fn new_renderer((width, height): (u32, u32)) -> Renderer {
    let context = RenderContext::new(width, height);
    Renderer::new(BackendType::Software, context).expect("renderer")
}

fn render(renderer: &mut Renderer, script: &str, time_cs: u32) -> Vec<u8> {
    let script = Script::parse(script).expect("parse");
    let frame = renderer.render_frame(&script, time_cs).expect("render");
    frame.data().to_vec()
}

/// Require the second of two scripts in the same memory to be drawn as a new
/// renderer draws it, and not like the first.
fn assert_redrawn(first: &str, second: &str) {
    assert_eq!(first.len(), second.len(), "the texts must not move");
    let mut memory = first.to_owned();
    let mut renderer = new_renderer((640, 360));
    let old = render(&mut renderer, &memory, 100);
    memory.clear();
    memory.push_str(second);
    let got = render(&mut renderer, &memory, 100);
    assert!(got != old, "the first frame again");
    assert!(got == render(&mut new_renderer((640, 360)), second, 100));
}

#[test]
fn an_edited_text_is_redrawn() {
    assert_redrawn(SCRIPT, &SCRIPT.replace("Subtitle", "Subtitel"));
}

#[test]
fn an_edited_style_or_header_is_redrawn() {
    assert_redrawn(SCRIPT, &SCRIPT.replace(",&H00FFFFFF,", ",&H0000FFFF,"));
    assert_redrawn(SCRIPT, &SCRIPT.replace("PlayResY: 360", "PlayResY: 720"));
}

/// The text does not go back to where its style had it before.
#[test]
fn an_edited_place_of_a_style_counts() {
    assert_redrawn(SCRIPT, &SCRIPT.replace(",2,2,5,10,", ",2,2,8,10,"));
    let script = SCRIPT.replace(",2,2,5,10,", ",2,2,2,10,");
    assert_redrawn(&script, &script.replace(",10,10,10,1", ",10,10,90,1"));
}

#[test]
fn edited_event_fields_are_redrawn() {
    let script = SCRIPT.replace("Default,,0,0,0,,", "Default,,00,0,0,,");
    let edited = SCRIPT.replace("Default,,0,0,0,,", "Default,,90,0,0,,");
    assert_redrawn(&script, &edited);
}

/// The new event ends before the frame's time.
#[test]
fn an_edited_event_time_counts() {
    let edited = SCRIPT.replace("0:00:10.00", "0:00:00.50");
    assert_redrawn(SCRIPT, &edited);
    assert_redrawn(&edited, SCRIPT);
}

/// `Banner` and `Scroll` move a text without tags in it.
#[test]
fn a_moving_effect_is_redrawn() {
    for effect in ["Banner;10", "Scroll up;0;360;10"] {
        let script = SCRIPT.replace("0,0,0,,", &format!("0,0,0,{effect},"));
        let mut renderer = new_renderer((640, 360));
        let first = render(&mut renderer, &script, 200);
        let second = render(&mut renderer, &script, 300);
        assert!(first != second, "{effect} stands still");
        let fresh = render(&mut new_renderer((640, 360)), &script, 300);
        assert!(second == fresh, "{effect}");
    }
}

/// There can be spaces before the name of a tag.
#[test]
fn a_moving_text_is_redrawn() {
    for tag in ["\\move(0,0,640,0)", "\\ move(0,0,640,0)"] {
        let script = SCRIPT.replace("Subtitle", &format!("{{{tag}}}Subtitle"));
        let mut renderer = new_renderer((640, 360));
        let first = render(&mut renderer, &script, 200);
        assert!(first != render(&mut renderer, &script, 300), "{tag}");
    }
}

#[test]
fn a_new_frame_size_is_redrawn() {
    let mut renderer = new_renderer((640, 360));
    render(&mut renderer, SCRIPT, 100);
    renderer.set_context(RenderContext::new(320, 180));
    let got = render(&mut renderer, SCRIPT, 100);
    assert!(got == render(&mut new_renderer((320, 180)), SCRIPT, 100));
    *renderer.context_mut() = RenderContext::new(640, 360);
    let got = render(&mut renderer, SCRIPT, 100);
    assert!(got == render(&mut new_renderer((640, 360)), SCRIPT, 100));
}

#[test]
fn an_unchanged_event_keeps_its_frame() {
    let mut renderer = new_renderer((640, 360));
    let first = render(&mut renderer, SCRIPT, 100);
    assert!(render(&mut renderer, SCRIPT, 200) == first);
}

/// The fields of a format line and the name of a section say how a script is
/// read, as does a comment that some converters write.
#[test]
fn an_edited_format_or_section_is_redrawn() {
    let swapped = "Name, MarginR, MarginL, MarginV, Effect, Text";
    let script = SCRIPT.replace(
        "PlayResX: 640\nPlayResY: 360",
        "PlayResX: 320\nPlayResY: 180\nLayoutResX: 640\nLayoutResY: 360",
    );
    let edited = script.replace("Name, MarginL, MarginR, MarginV, Effect, Text", swapped);
    assert_redrawn(&script, &edited);
    assert_redrawn(SCRIPT, &SCRIPT.replace("[V4+ Styles]", "[V4 Styles] "));
    let unnamed = SCRIPT
        .replace("End, Style, Name", "End, Style, Speaker")
        .replace("10.00,Default,", "10.00,,");
    assert_redrawn(&unnamed, &unnamed.replace("End, Style", "End, Other"));
}
