//! Blurred text (`\blur`, `\be`) cuts the fill out of its border and shadow
//! under the same rules as sharp text: a translucent, transparent or fading
//! fill does not show the border through it, as in libass.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: u32 = 640;
const H: u32 = 360;

/// Render `HIM` (white fill, red border of width `outline`, blue shadow of
/// `shadow`) with `override_tags` at `time_cs`, as RGBA.
fn render(override_tags: &str, outline: u32, shadow: u32, time_cs: u32) -> Vec<u8> {
    let text = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,96,&H00FFFFFF,&H000000FF,&H000000FF,&H00FF0000,1,0,0,0,100,100,0,0,1,{outline},{shadow},5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{override_tags}}}HIM\n"
    );
    let script = Script::parse(&text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(W, H)).expect("renderer");
    renderer
        .render_frame(&script, time_cs)
        .expect("render")
        .data()
        .to_vec()
}

/// Pixel indices inside the glyphs, away from their edges: where the same
/// line with an opaque fill is solid white.
fn glyph_interior(blur: &str) -> Vec<usize> {
    let opaque = render(blur, 4, 0, 500);
    let interior: Vec<usize> = opaque
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, px)| px.iter().all(|&c| c == 255))
        .map(|(i, _)| i)
        .collect();
    assert!(interior.len() > 500, "glyphs need a solid interior");
    interior
}

fn pixel(frame: &[u8], i: usize) -> [u8; 4] {
    [
        frame[4 * i],
        frame[4 * i + 1],
        frame[4 * i + 2],
        frame[4 * i + 3],
    ]
}

#[test]
fn transparent_fill_cuts_blurred_border() {
    for blur in [r"\blur2", r"\be2"] {
        let frame = render(&format!(r"{blur}\1a&HFF&"), 4, 0, 500);
        for i in glyph_interior(blur) {
            assert_eq!(pixel(&frame, i)[3], 0, "{blur}: border under the fill");
        }
    }
}

#[test]
fn translucent_fill_shows_no_blurred_border_through_it() {
    let frame = render(r"\blur2\1a&H80&", 4, 0, 500);
    for i in glyph_interior(r"\blur2") {
        let [r, g, b, a] = pixel(&frame, i);
        assert!((120..=135).contains(&a), "fill alpha {a}");
        assert_eq!((r, g), (b, b), "border tints the fill");
    }
}

#[test]
fn fading_fill_cuts_blurred_border() {
    let frame = render(r"\blur2\fad(1000,0)", 4, 0, 50);
    for i in glyph_interior(r"\blur2") {
        let [r, g, b, _] = pixel(&frame, i);
        assert_eq!((r, g), (b, b), "border tints the fading fill");
    }
}

#[test]
fn transparent_fill_cuts_blurred_shadow_too() {
    let unshadowed = render(r"\blur2\1a&HFF&", 4, 0, 500);
    let shadowed = render(r"\blur2\1a&HFF&", 4, 8, 500);
    let offset = 8 * W as usize + 8;
    let under: Vec<usize> = glyph_interior(r"\blur2")
        .into_iter()
        .map(|i| i + offset)
        .filter(|&i| pixel(&unshadowed, i)[3] == 0)
        .collect();
    assert!(under.len() > 100, "shadowed interior left uncovered");
    for i in under {
        assert_eq!(pixel(&shadowed, i)[3], 0, "shadow under the fill");
    }
}

#[test]
fn transparent_fill_without_border_casts_no_blurred_shadow() {
    let frame = render(r"\blur2\1a&HFF&", 0, 4, 500);
    assert!(frame.chunks_exact(4).all(|px| px[3] == 0));
    let opaque = render(r"\blur2", 0, 4, 500);
    assert!(opaque.chunks_exact(4).any(|px| px[0] == 0 && px[2] > 100));
}

/// Distance in pixels, along the frame's middle row, from where the text's
/// left edge first reaches 2% alpha to where it reaches 50%, between pixels.
fn left_edge_spread(frame: &[u8]) -> f32 {
    let row = (H / 2) as usize * W as usize * 4;
    let alphas: Vec<u8> = frame[row..row + W as usize * 4]
        .chunks_exact(4)
        .map(|px| px[3])
        .collect();
    let reaches = |level: f32| {
        let at = alphas.iter().position(|&a| f32::from(a) >= level);
        let at = at.expect("text on row");
        let (before, after) = (f32::from(alphas[at - 1]), f32::from(alphas[at]));
        at as f32 - (after - level) / (after - before)
    };
    reaches(127.5) - reaches(5.1)
}

#[test]
fn blur_spreads_edges_by_the_libass_radius_scale() {
    assert!(left_edge_spread(&render("", 0, 0, 500)) < 1.5);
    let spread = left_edge_spread(&render(r"\blur4", 0, 0, 500));
    assert!((6.7..7.3).contains(&spread), "2%-50% spread {spread}");
}
