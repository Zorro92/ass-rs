//! SSA styles as libass reads them: the border takes the back colour (the
//! tertiary colour is unused), `AlphaLevel` clamped to 0-255 is the alpha of
//! the primary, secondary and border colours, and the back colour's alpha is
//! 0x80.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

fn frame(source: &str) -> Vec<u8> {
    let script = Script::parse(source).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(320, 180)).expect("renderer");
    renderer
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

/// An SSA line whose style has `AlphaLevel` `alpha_level`.
fn ssa(alpha_level: &str) -> Vec<u8> {
    frame(&format!(
        "[Script Info]\nScriptType: v4.00\nPlayResX: 320\nPlayResY: 180\nScaledBorderAndShadow: yes\n\n[V4 Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding\nStyle: Default,Arial,48,&HFFFFFF,&H0000FF,&H00FF00,&HFF0000,0,0,1,3,4,2,10,10,10,{alpha_level},1\n\n[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: Marked=0,0:00:00.00,0:00:10.00,Default,,0,0,0,,Ag\n"
    ))
}

/// The same line as an ASS script whose colours have alpha `front`, with a
/// border in the back colour and a back colour at alpha 0x80.
fn ass(front: &str) -> Vec<u8> {
    frame(&format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 320\nPlayResY: 180\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,48,&H{front}FFFFFF,&H{front}0000FF,&H{front}FF0000,&H80FF0000,0,0,0,0,100,100,0,0,1,3,4,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,Ag\n"
    ))
}

#[test]
fn alpha_level_sets_the_front_colours_alpha() {
    assert!(ssa("&H60") == ass("60"));
}

#[test]
fn alpha_level_is_clamped() {
    assert!(ssa("&H3FF") == ass("FF"), "above 255");
    assert!(ssa("&HFFFFFFEA") == ass("00"), "negative");
}
