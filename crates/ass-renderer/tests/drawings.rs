//! `\p` drawings are drawn like glyphs, as in libass: they fade, animate
//! their colours, take the style's border and shadow, keep the border under
//! the fill, and scale with `\fscx`/`\fscy`.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// A 100 by 100 box with its top-left corner at (100, 100).
const BOX: &str = r"\an7\pos(100,100)\p1}m 0 0 l 100 0 100 100 0 100{\p0";

/// Render one line at `time_cs` with a style of border `outline` and shadow
/// `shadow`, white fill, red border and green shadow, all opaque.
fn render(tags: &str, outline: f32, shadow: f32, time_cs: u32) -> Vec<u8> {
    let text = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H000000FF,&H0000FF00,0,0,0,0,100,100,0,0,1,{outline},{shadow},7,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{tags}{BOX}}}\n"
    );
    let script = Script::parse(&text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    renderer
        .render_frame(&script, time_cs)
        .expect("render")
        .data()
        .to_vec()
}

fn pixel(frame: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = 4 * (y * W + x);
    [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
}

#[test]
fn a_drawing_fades_in() {
    let half = pixel(&render(r"\fad(1000,0)", 0.0, 0.0, 50), 150, 150);
    let full = pixel(&render(r"\fad(1000,0)", 0.0, 0.0, 150), 150, 150);
    assert!((96..=160).contains(&half[3]), "half-way alpha {half:?}");
    assert_eq!(full[3], 255);
}

#[test]
fn a_drawing_animates_its_colour() {
    let start = pixel(&render(r"\t(0,1000,\1c&H0000FF&)", 0.0, 0.0, 0), 150, 150);
    let end = pixel(&render(r"\t(0,1000,\1c&H0000FF&)", 0.0, 0.0, 200), 150, 150);
    assert_eq!(start, [255, 255, 255, 255]);
    assert_eq!(end, [255, 0, 0, 255]);
}

#[test]
fn a_drawing_casts_the_style_shadow() {
    let frame = render("", 0.0, 4.0, 100);
    assert_eq!(
        pixel(&frame, 202, 202),
        [0, 255, 0, 255],
        "shadow below right"
    );
    assert_eq!(pixel(&frame, 150, 150), [255, 255, 255, 255], "fill on top");
}

#[test]
fn a_drawing_takes_the_style_border_outside_its_fill() {
    let frame = render("", 3.0, 0.0, 100);
    assert_eq!(
        pixel(&frame, 98, 150),
        [255, 0, 0, 255],
        "border left of the box"
    );
    assert_eq!(
        pixel(&frame, 101, 150),
        [255, 255, 255, 255],
        "fill over the border"
    );
}

#[test]
fn a_drawing_scales_with_fscx_and_fscy() {
    let frame = render(r"\fscx200\fscy50", 0.0, 0.0, 100);
    assert_eq!(pixel(&frame, 290, 120)[3], 255, "twice as wide");
    assert_eq!(pixel(&frame, 150, 160)[3], 0, "half as tall");
}
