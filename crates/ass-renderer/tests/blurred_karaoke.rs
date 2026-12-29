//! Karaoke on blurred text: syllables not yet sung show the secondary colour
//! and a `\kf` sweep splits the blurred fill between the two colours, as in
//! libass, instead of the whole line showing the primary colour.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: u32 = 640;
const H: u32 = 360;

/// Render `text` (white primary, red secondary, no border or shadow) at
/// `time_cs`, as premultiplied RGBA.
fn render(text: &str, time_cs: u32) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,96,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,1,0,0,0,100,100,0,0,1,0,0,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(W, H)).expect("renderer");
    renderer
        .render_frame(&script, time_cs)
        .expect("render")
        .data()
        .to_vec()
}

/// Solid pixels (alpha above 200) as `(column, is_red)`: red is the
/// secondary colour, white the primary.
fn solid_colours(frame: &[u8]) -> Vec<(usize, bool)> {
    frame
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, px)| px[3] > 200)
        .map(|(i, px)| (i % W as usize, px[1] < 60))
        .collect()
}

#[test]
fn unsung_blurred_syllables_use_the_secondary_colour() {
    let text = r"{\blur2\k10\k90}H{\k100}IM";
    let reds = |time_cs| {
        solid_colours(&render(text, time_cs))
            .iter()
            .filter(|&&(_, red)| red)
            .count()
    };
    assert!(reds(50) > 200, "IM is not sung yet");
    assert_eq!(reds(250), 0, "every syllable is sung");
    let before = solid_colours(&render(text, 0));
    assert!(before.iter().all(|&(_, red)| red), "nothing is sung at 0");
}

#[test]
fn blurred_fill_sweep_splits_the_colours() {
    let solid = solid_colours(&render(r"{\blur2\kf200}HIM", 100));
    let left = solid.iter().map(|&(x, _)| x).min().expect("text");
    let right = solid.iter().map(|&(x, _)| x).max().expect("text");
    let quarter = (right - left) / 4;
    assert!(solid
        .iter()
        .filter(|&&(x, _)| x < left + quarter)
        .all(|&(_, red)| !red));
    assert!(solid
        .iter()
        .filter(|&&(x, _)| x > right - quarter)
        .all(|&(_, red)| red));
}

/// libass splits a sweep at the leftmost ink plus progress times the advance
/// width, so at half progress the split lies right of the ink's middle (by
/// about half the side bearings), not left of it.
#[test]
fn blurred_fill_sweep_splits_from_the_leftmost_ink() {
    for tags in [r"\blur2", r"\blur5", r"\blur2\fscx200"] {
        let solid = solid_colours(&render(&format!(r"{{{tags}\kf200}}HIM"), 100));
        let left = solid.iter().map(|&(x, _)| x).min().expect("text");
        let right = solid.iter().map(|&(x, _)| x).max().expect("text");
        let middle = (left + right) / 2;
        let last_sung = solid.iter().filter(|p| !p.1).map(|p| p.0).max();
        let first_unsung = solid.iter().filter(|p| p.1).map(|p| p.0).min();
        assert!(
            last_sung.expect("sung part") >= middle - 3,
            "{tags}: {last_sung:?} vs {middle}"
        );
        assert!(
            first_unsung.expect("unsung part") > middle,
            "{tags}: {first_unsung:?} vs {middle}"
        );
    }
}
