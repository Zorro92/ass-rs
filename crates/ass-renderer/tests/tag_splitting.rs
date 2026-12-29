//! Where one override tag ends and the next starts, as in libass
//! (`ass_parse_tags`): a tag's arguments run from its first `(` to the next
//! `)`, and only a backslash starts a tag.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render an event of ten seconds with the override block `{block}` at half
/// a second.
fn render(block: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,60,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,3,2,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{block}}}Tags\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(640, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 50).expect("render");
    frame.data().to_vec()
}

fn assert_same(block: &str, meaning: &str) {
    assert!(render(meaning) != render(r"\an5"), "{meaning} does nothing");
    assert!(render(block) == render(meaning), "{block} is not {meaning}");
}

/// The first `)` ends the `\t` even when it belongs to a tag inside it, so
/// what follows is not animated.
#[test]
fn a_transform_ends_at_the_first_closing_parenthesis() {
    assert_same(
        r"\t(0,1000,\fscx200\clip(0,0,640,360)\frz40)",
        r"\fscx150\frz40",
    );
    assert_same(r"\t(0,1000,\clip(0,0,640,360))\frz40", r"\frz40");
}

#[test]
fn a_stray_closing_parenthesis_ends_no_other_tag() {
    assert_same(r"\frz40)\fscx150", r"\frz40\fscx150");
}

#[test]
fn text_between_tags_is_ignored() {
    assert_same(r"\pos(200,100) \frz40", r"\pos(200,100)\frz40");
    assert_same(r"\pos(200,100)frz20\fscx150", r"\pos(200,100)\fscx150");
    assert_same(r"frz20\fscx150", r"\fscx150");
}
