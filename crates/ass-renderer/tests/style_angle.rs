//! A style's Angle field rotates its events as `\frz` does, as in libass,
//! and `\t(\frz)` starts from it.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

fn render(angle: &str, tags: &str, time_cs: u32) -> Vec<u8> {
    let text = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,{angle},1,0,0,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{tags}}}MMMMMM\n"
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
fn style_angle_rotates_the_text() {
    let (w, h) = ink_size(&render("90", "", 0));
    assert!(h > 2 * w, "upright column expected, ink {w}x{h}");
}

#[test]
fn frz_overrides_the_style_angle() {
    let (w, h) = ink_size(&render("90", r"\frz0", 0));
    assert!(w > 2 * h, "flat line expected, ink {w}x{h}");
}

#[test]
fn t_frz_starts_from_the_style_angle() {
    let (w, h) = ink_size(&render("90", r"\t(0,10000,\frz0)", 0));
    assert!(h > 2 * w, "still upright at the start, ink {w}x{h}");
}
