//! A style's Bold, Italic, Underline and StrikeOut fields are on for any
//! non-zero integer, as libass reads them, not only for `-1`.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render `Text` in a style whose Bold, Italic, Underline and StrikeOut
/// columns are `flags`.
fn render(flags: [&str; 4]) -> Vec<u8> {
    let [bold, italic, underline, strikeout] = flags;
    let text = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,{bold},{italic},{underline},{strikeout},100,100,0,0,1,0,0,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,Text\n"
    );
    let script = Script::parse(&text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    renderer
        .render_frame(&script, 500)
        .expect("render")
        .data()
        .to_vec()
}

/// Each flag on its own, set to `value`.
fn each_flag(value: &str) -> [Vec<u8>; 4] {
    [0, 1, 2, 3].map(|on| {
        let mut flags = ["0"; 4];
        flags[on] = value;
        render(flags)
    })
}

#[test]
fn any_non_zero_style_flag_is_on() {
    let plain = render(["0"; 4]);
    let minus_one = each_flag("-1");
    for (i, frame) in minus_one.iter().enumerate() {
        assert_ne!(frame, &plain, "flag {i} at -1 changes nothing");
    }
    for value in ["1", "5", " 1"] {
        assert_eq!(each_flag(value), minus_one, "flags at {value:?}");
    }
}

#[test]
fn zero_or_unparsable_style_flags_are_off() {
    let plain = render(["0"; 4]);
    for value in ["00", "x", ""] {
        assert_eq!(render([value; 4]), plain, "flags at {value:?}");
    }
}
