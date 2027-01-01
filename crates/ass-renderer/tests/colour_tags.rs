//! Colour tags are read as libass reads them: any `&` and `H` in front are
//! skipped, then a hexadecimal number of any length is the `BBGGRR` colour,
//! so `\c&0000FF&` and `\c&HFF&` are both red.

#![cfg(feature = "software-backend")]

use ass_core::parser::Script;
use ass_renderer::backends::coverage::RenderBitmap;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// RGB of the fill at `time_cs` (the style fill is white).
fn fill(override_tags: &str, time_cs: u32) -> [u8; 3] {
    let text = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{override_tags}}}HIM\n"
    );
    let script = Script::parse(&text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    let bitmaps = renderer
        .render_frame_bitmaps(&script, time_cs)
        .expect("bitmaps");
    match bitmaps.first() {
        Some(RenderBitmap::Coverage { color, .. }) => [color[0], color[1], color[2]],
        _ => panic!("expected a coverage bitmap"),
    }
}

#[test]
fn colours_without_h_are_read() {
    assert_eq!(fill(r"\c&0000FF&", 0), [255, 0, 0]);
    assert_eq!(fill(r"\1c&FF0000&", 0), [0, 0, 255]);
}

#[test]
fn short_colours_are_read() {
    assert_eq!(fill(r"\c&HFF&", 0), [255, 0, 0]);
    assert_eq!(fill(r"\c&HFF00&", 0), [0, 255, 0]);
}

#[test]
fn transforms_read_colours_like_tags() {
    assert_eq!(fill(r"\t(0,1000,\c&FF0000&)", 500), [0, 0, 255]);
    assert_eq!(fill(r"\t(0,1000,\c&HFF&)", 500), [255, 0, 0]);
}

/// The colour of a syllable before it is sung.
#[test]
fn the_second_colour_is_read() {
    assert_eq!(fill(r"\k100\k500", 50), [255, 0, 0]);
    assert_eq!(fill(r"\k100\k500\2c&HFF00&", 50), [0, 255, 0]);
    assert_eq!(fill(r"\k100\k500\2c&HFF00&\2c", 50), [255, 0, 0]);
}
