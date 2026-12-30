//! Tags that leave the look of the text as it is do not split it: it is
//! shaped and drawn as one run, as in libass (`split_style_runs`).
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render `text` in kerned white Arial with a wide half transparent border,
/// which shows where two runs overlap.
fn render(text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes\nKerning: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,90,&H00FFFFFF,&H000000FF,&H80FF0000,&H80000000,0,0,0,0,100,100,0,0,1,8,6,5,10,10,10,1\nStyle: Same,Arial,90,&H00FFFFFF,&H000000FF,&H80FF0000,&H80000000,0,0,0,0,100,100,0,0,1,8,6,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    Renderer::new(BackendType::Software, RenderContext::new(640, 360))
        .expect("renderer")
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

#[test]
fn tags_that_change_nothing_do_not_split_the_text() {
    let whole = render("WAVE");
    for tag in [
        r"\i0",
        r"\r",
        r"\rSame",
        r"\fs90\fnArial",
        r"\1c&HFFFFFF&\3a&H80&",
        r"\bord8\xbord8\shad6",
        r"\frz0\frx0\fax0\blur0\be0",
        r"\t(5000,6000,\c&HFF&)",
    ] {
        assert!(whole == render(&format!("WA{{{tag}}}VE")), "{tag}");
    }
}

#[test]
fn tags_that_change_the_look_split_the_text() {
    let whole = render("WAVE");
    for tag in [
        r"\c&HFEFFFF&",
        r"\2c&HFF&\2a&H80&",
        r"\ybord7",
        r"\yshad5",
        r"\fsp1",
        r"\be1",
        r"\u1",
        r"\b400",
    ] {
        assert!(whole != render(&format!("WA{{{tag}}}VE")), "{tag}");
    }
}
