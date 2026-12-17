//! Rendering the same script into a frame twice the size of its `PlayRes` must
//! scale glyph sizes, line layout and wrapping by the same factor.

#![cfg(feature = "software-backend")]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

fn script(wrap_style: u8, text: &str) -> String {
    format!(
        "[Script Info]
ScriptType: v4.00+
PlayResX: 640
PlayResY: 360
WrapStyle: {wrap_style}

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,20,20,20,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}
"
    )
}

/// Alpha channel of the frame rendered at `scale` times the script's PlayRes.
fn alpha(text: &str, scale: u32) -> (usize, Vec<u8>) {
    let (width, height) = (640 * scale, 360 * scale);
    let script = Script::parse(text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(width, height)).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("render");
    let alpha = frame.data().chunks_exact(4).map(|p| p[3]).collect();
    (width as usize, alpha)
}

/// Inked bounds `(left, top, right, bottom)`, inclusive.
fn ink_bounds(width: usize, alpha: &[u8]) -> (usize, usize, usize, usize) {
    let inked = || {
        alpha
            .iter()
            .enumerate()
            .filter(|(_, &a)| a >= 128)
            .map(|(i, _)| (i % width, i / width))
    };
    let xs = inked().map(|(x, _)| x);
    let ys = inked().map(|(_, y)| y);
    (
        xs.clone().min().expect("ink"),
        ys.clone().min().expect("ink"),
        xs.max().expect("ink"),
        ys.max().expect("ink"),
    )
}

/// Number of separate horizontal bands of ink (rendered lines).
fn ink_bands(width: usize, alpha: &[u8]) -> usize {
    let rows: Vec<bool> = alpha
        .chunks_exact(width)
        .map(|row| row.iter().any(|&a| a >= 128))
        .collect();
    rows.windows(2).filter(|w| !w[0] && w[1]).count() + usize::from(rows[0])
}

fn assert_doubles(small: f32, large: f32, what: &str) {
    let ratio = large / small;
    assert!(
        (1.9..=2.1).contains(&ratio),
        "{what} scaled by {ratio}, expected 2 ({small} -> {large})"
    );
}

#[test]
fn glyph_height_scales_with_frame() {
    let text = script(0, "HHH");
    let (w1, a1) = alpha(&text, 1);
    let (w2, a2) = alpha(&text, 2);
    let (_, top1, _, bottom1) = ink_bounds(w1, &a1);
    let (_, top2, _, bottom2) = ink_bounds(w2, &a2);
    assert_doubles(
        (bottom1 - top1 + 1) as f32,
        (bottom2 - top2 + 1) as f32,
        "glyph height",
    );
}

#[test]
fn multi_segment_line_stays_centred_when_scaled() {
    let text = script(0, r"HHHH{\c&H0000FF&}HHHH");
    let (w1, a1) = alpha(&text, 1);
    let (w2, a2) = alpha(&text, 2);
    let (left1, _, right1, _) = ink_bounds(w1, &a1);
    let (left2, _, right2, _) = ink_bounds(w2, &a2);
    assert_doubles(
        (right1 - left1 + 1) as f32,
        (right2 - left2 + 1) as f32,
        "line width",
    );
    assert_doubles((left1 + right1) as f32, (left2 + right2) as f32, "centre");
}

#[test]
fn wrapping_does_not_depend_on_frame_size() {
    let text = script(
        0,
        "This line of subtitle text is long enough that it has to wrap onto more lines",
    );
    let (w1, a1) = alpha(&text, 1);
    let (w2, a2) = alpha(&text, 2);
    let lines = ink_bands(w1, &a1);
    assert!(lines > 1, "expected the line to wrap, got {lines} line(s)");
    assert_eq!(lines, ink_bands(w2, &a2));
}
