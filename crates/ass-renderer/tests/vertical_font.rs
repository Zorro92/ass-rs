//! A font name starting with `@` asks for vertical text, as in libass:
//! glyphs of characters from U+02F1 up are turned a quarter turn
//! anticlockwise and advance by the font's vertical advance, while lower
//! characters (Latin) stay as they are.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

fn render(tags: &str, text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,60,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{tags}}}{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    renderer
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

/// Width and height of the inked area.
fn ink_size(frame: &[u8]) -> (usize, usize) {
    let inked: Vec<(usize, usize)> = (0..frame.len() / 4)
        .filter(|i| frame[4 * i + 3] > 0)
        .map(|i| (i % W, i / W))
        .collect();
    let xs = inked.iter().map(|p| p.0);
    let ys = inked.iter().map(|p| p.1);
    (
        xs.clone().max().unwrap_or(0) - xs.min().unwrap_or(0),
        ys.clone().max().unwrap_or(0) - ys.min().unwrap_or(0),
    )
}

#[test]
fn glyphs_from_u02f1_up_lie_on_their_side() {
    let (_, upright) = ink_size(&render(r"\fnArial", "\u{406}"));
    let (_, turned) = ink_size(&render(r"\fn@Arial", "\u{406}"));
    assert!(
        2 * turned < upright,
        "turned height {turned}, upright {upright}"
    );
}

#[test]
fn latin_glyphs_stay_upright() {
    let upright = ink_size(&render(r"\fnArial", "I"));
    let vertical = ink_size(&render(r"\fn@Arial", "I"));
    assert_eq!(vertical, upright);
}
