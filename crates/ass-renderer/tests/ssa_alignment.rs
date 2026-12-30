//! SSA's old alignment numbers, as libass reads them: 1-3 bottom, 5-7 top
//! and 9-11 middle, left to right. `\a` always uses them, as does an SSA
//! style's `Alignment`; `\a4` and `\a8` act as `\a5`, and an SSA style's 4
//! and 8 as 11 and 3.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const ASS_HEAD: &str = "[Script Info]\nScriptType: v4.00+\nPlayResX: 320\nPlayResY: 180\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";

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

fn ass_line(tags: &str) -> Vec<u8> {
    frame(&format!(
        "{ASS_HEAD}Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{tags}}}Ag\n"
    ))
}

#[test]
fn a_tags_use_the_old_numbers() {
    for (legacy, numpad) in [(1, 1), (3, 3), (6, 8), (7, 9), (9, 4), (10, 5), (11, 6)] {
        assert!(
            ass_line(&format!(r"\a{legacy}")) == ass_line(&format!(r"\an{numpad}")),
            "\\a{legacy} should be \\an{numpad}"
        );
    }
}

#[test]
fn a4_and_a8_act_as_a5() {
    assert!(ass_line(r"\a4") == ass_line(r"\an7"));
    assert!(ass_line(r"\a8") == ass_line(r"\an7"));
}

#[test]
fn ssa_styles_use_the_old_numbers() {
    let ssa = |alignment: u8| {
        frame(&format!(
            "[Script Info]\nScriptType: v4.00\nPlayResX: 320\nPlayResY: 180\n\n[V4 Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, TertiaryColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, AlphaLevel, Encoding\nStyle: Default,Arial,40,&HFFFFFF,&HFF0000,&H000000,&H000000,0,0,1,0,0,{alignment},10,10,10,0,1\n\n[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: Marked=0,0:00:00.00,0:00:10.00,Default,,0,0,0,,Ag\n"
        ))
    };
    assert!(ssa(9) == ass_line(r"\an4"), "9 is middle left");
    assert!(ssa(6) == ass_line(r"\an8"), "6 is top centre");
    assert!(ssa(8) == ass_line(r"\an3"), "8 is read as 3");
    assert!(ssa(4) == ass_line(r"\an6"), "4 is read as 11");
    assert!(ssa(0) == ass_line(r"\an1"), "0 has no column");
    assert!(ssa(20) == ass_line(r"\an7"), "nor does 20");
}
