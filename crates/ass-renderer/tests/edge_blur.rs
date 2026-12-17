//! `\be` (edge blur) rendering: libass's box-blur passes, applied to the
//! border and shadow, and to the fill only when there is no border.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render one line at 2 s with a style whose border width is `outline`.
fn render(outline: u32, text: &str) -> Vec<u8> {
    let script_text = format!(
        "[Script Info]\nPlayResX: 1280\nPlayResY: 720\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,{outline},0,5,30,30,30,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script_text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(1280, 720)).expect("renderer");
    renderer
        .render_frame(&script, 200)
        .expect("render")
        .data()
        .to_vec()
}

/// Pixels with any coverage.
fn covered(data: &[u8]) -> usize {
    data.chunks_exact(4).filter(|px| px[3] > 0).count()
}

/// Fully opaque pixels whose red channel is white (`true`) or black (`false`).
fn solid(data: &[u8], white: bool) -> usize {
    data.chunks_exact(4)
        .filter(|px| px[3] >= 250 && if white { px[0] >= 250 } else { px[0] <= 5 })
        .count()
}

#[test]
fn be_softens_and_spreads_borderless_fill() {
    let sharp = render(0, "EDGE");
    let blurred = render(0, "{\\be8}EDGE");
    assert!(solid(&sharp, true) > 500, "sharp text needs a solid fill");
    assert!(
        solid(&blurred, true) < solid(&sharp, true),
        "\\be8 should soften the fill ({} vs {} solid)",
        solid(&blurred, true),
        solid(&sharp, true)
    );
    assert!(
        covered(&blurred) > covered(&sharp),
        "\\be8 should spread the fill ({} vs {} covered)",
        covered(&blurred),
        covered(&sharp)
    );
}

#[test]
fn be_with_border_softens_border_and_keeps_fill_sharp() {
    let sharp = render(4, "EDGE");
    let blurred = render(4, "{\\be3}EDGE");
    let (sharp_ring, blurred_ring) = (solid(&sharp, false), solid(&blurred, false));
    let (sharp_fill, blurred_fill) = (solid(&sharp, true), solid(&blurred, true));
    assert!(
        sharp_ring > 500 && sharp_fill > 500,
        "sharp text needs ring and fill"
    );
    assert!(
        blurred_ring * 10 < sharp_ring * 9,
        "\\be3 should soften the border ({blurred_ring} vs {sharp_ring} solid)"
    );
    assert_eq!(
        blurred_fill, sharp_fill,
        "\\be3 should leave the fill sharp"
    );
}

#[test]
fn be_values_round_like_libass() {
    assert!(render(0, "{\\be0.4}EDGE") == render(0, "EDGE"));
    assert!(render(0, "{\\be1.6}EDGE") == render(0, "{\\be2}EDGE"));
    assert!(render(0, "{\\be8\\be}EDGE") == render(0, "EDGE"));
    assert!(render(0, "{\\be1}EDGE") != render(0, "EDGE"));
}

#[test]
fn transform_animates_be_not_blur() {
    let animated = render(0, "{\\t(0,1000,\\be6)}EDGE");
    assert!(animated == render(0, "{\\be6}EDGE"));
    assert!(animated != render(0, "{\\blur6}EDGE"));
}

#[test]
fn be_applies_on_the_clipped_vector_path() {
    let clip = "\\clip(0,0,1280,720)";
    let sharp = render(0, &format!("{{{clip}}}EDGE"));
    let blurred = render(0, &format!("{{{clip}\\be8}}EDGE"));
    assert!(
        covered(&blurred) > covered(&sharp) && solid(&blurred, true) < solid(&sharp, true),
        "\\be8 with \\clip should blur the fill ({} vs {} covered)",
        covered(&blurred),
        covered(&sharp)
    );
    let bordered = render(4, &format!("{{{clip}\\be3}}EDGE"));
    let plain = render(4, &format!("{{{clip}}}EDGE"));
    assert!(solid(&bordered, false) * 10 < solid(&plain, false) * 9);
    assert!(solid(&bordered, true) * 10 >= solid(&plain, true) * 9);
}
