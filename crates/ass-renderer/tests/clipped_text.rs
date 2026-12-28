//! A rectangular `\clip` crops text and drawings with hard, whole-pixel edges, as libass
//! crops its bitmaps: inside the rectangle the pixels are exactly the
//! unclipped ones, outside they are empty (and the reverse for `\iclip`).
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;
const H: usize = 360;

fn render(tags: &str) -> Vec<u8> {
    render_line(tags, "Clipped")
}

fn render_line(tags: &str, body: &str) -> Vec<u8> {
    let text = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,80,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,3,2,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\pos(320,180){tags}}}{body}\n"
    );
    let script = Script::parse(&text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    renderer
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

/// Whether pixel `(x, y)` lies in the half-open rectangle `x0..x1`, `y0..y1`.
fn inside((x, y): (usize, usize), (x0, y0, x1, y1): (usize, usize, usize, usize)) -> bool {
    (x0..x1).contains(&x) && (y0..y1).contains(&y)
}

/// Require `clipped` to equal `full` where `keep` holds and to be empty
/// elsewhere, and the clip to cut through ink on both sides.
fn assert_cropped(full: &[u8], clipped: &[u8], keep: impl Fn((usize, usize)) -> bool) {
    let (mut kept, mut cut) = (0, 0);
    for (i, (want, got)) in full
        .chunks_exact(4)
        .zip(clipped.chunks_exact(4))
        .enumerate()
    {
        let at = (i % W, i / W);
        if keep(at) {
            assert_eq!(got, want, "kept pixel {at:?} changed");
            kept += usize::from(want[3] > 0);
        } else {
            assert_eq!(got, [0; 4], "pixel {at:?} outside the clip was drawn");
            cut += usize::from(want[3] > 0);
        }
    }
    assert!(kept > 0 && cut > 0, "the clip should cut through the text");
    assert_eq!(clipped.len(), W * H * 4);
}

#[test]
fn a_clip_keeps_exactly_the_pixels_inside_its_rounded_rectangle() {
    let full = render("");
    let clipped = render(r"\clip(250.4,160.6,390.5,200)");
    assert_cropped(&full, &clipped, |at| inside(at, (250, 161, 391, 200)));
}

#[test]
fn an_inverse_clip_keeps_exactly_the_pixels_outside_it() {
    let full = render("");
    let clipped = render(r"\iclip(250,160,390,200)");
    assert_cropped(&full, &clipped, |at| !inside(at, (250, 160, 390, 200)));
}

#[test]
fn a_clip_crops_a_drawing_the_same_way() {
    let shape = r"m 0 0 b 80 -40 160 40 240 0 l 240 90 b 160 130 80 50 0 90";
    let full = render_line(r"\p1", shape);
    let clipped = render_line(r"\clip(250.6,160,330,195.5)\p1", shape);
    assert_cropped(&full, &clipped, |at| inside(at, (251, 160, 330, 196)));
}
