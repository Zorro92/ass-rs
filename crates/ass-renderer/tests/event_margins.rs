//! Event margins placed the way libass places them: each event margin that
//! reads as a non-zero integer overrides the style's, and lines are laid out
//! in the band between the left and right margins.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const FORMATS: &str = "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding";

/// Render one event at 2 s on a 1280×720 frame with `PlayRes` 1280×720.
/// `style_margins` is the style's `MarginL, MarginR, MarginV`, and
/// `event_margins` the event's.
fn render(style_margins: &str, event_margins: &str, text: &str) -> Vec<u8> {
    let script_text = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 1280\nPlayResY: 720\n\n[V4+ Styles]\n{FORMATS}\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,{style_margins},1\nStyle: Other,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,60,20,90,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,{event_margins},,{text}\n"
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

/// Bounding box `(x0, y0, x1, y1)` of covered pixels.
fn ink(data: &[u8]) -> (usize, usize, usize, usize) {
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (i, px) in data.chunks_exact(4).enumerate() {
        if px[3] > 0 {
            let (x, y) = (i % 1280, i / 1280);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    assert!(x0 <= x1, "nothing was drawn");
    (x0, y0, x1, y1)
}

/// Horizontal shift of the ink between two renders.
fn shift_x(from: &[u8], to: &[u8]) -> i64 {
    ink(to).0 as i64 - ink(from).0 as i64
}

#[test]
fn centred_lines_are_centred_between_the_margins() {
    let screen = render("0,0,0", "0,0,0", "Margins");
    let band = render("40,40,40", "300,0,0", "Margins");
    assert_eq!(
        shift_x(&screen, &band),
        130,
        "the band [300, 1240] is centred 130 px right of the screen centre"
    );
}

#[test]
fn left_and_right_columns_follow_their_own_margin() {
    let left = render("0,0,0", "0,0,0", "{\\an1}Margins");
    let left_moved = render("0,0,0", "300,0,0", "{\\an1}Margins");
    assert_eq!(shift_x(&left, &left_moved), 300);

    let right = render("0,0,0", "0,0,0", "{\\an3}Margins");
    let right_moved = render("0,0,0", "0,200,0", "{\\an3}Margins");
    assert_eq!(shift_x(&right, &right_moved), -200);
}

#[test]
fn vertical_margin_moves_top_and_bottom_rows() {
    let top = render("0,0,0", "0,0,0", "{\\an8}Margins");
    let top_moved = render("0,0,0", "0,0,100", "{\\an8}Margins");
    assert_eq!(ink(&top_moved).1 - ink(&top).1, 100);

    let bottom = render("0,0,0", "0,0,20", "Margins");
    let bottom_moved = render("0,0,0", "0,0,120", "Margins");
    assert_eq!(ink(&bottom).3 - ink(&bottom_moved).3, 100);
}

#[test]
fn the_last_named_style_sets_the_margins_of_the_event() {
    let other = render("60,20,90", "0,0,0", "Margins");
    let default = render("0,0,0", "0,0,0", "Margins");
    assert_ne!(other, default);
    for (text, expected) in [
        (r"{\rOther}Margins", &other),
        (r"Mar{\rOther}gins", &other),
        (r"Margins{\rOther}", &other),
        (r"{\rOther}Mar{\r}gins", &default),
        (r"{\rNone}Margins", &default),
    ] {
        assert!(render("0,0,0", "0,0,0", text) == *expected, "{text}");
    }
    let own = render("0,0,0", "9,9,9", "Margins");
    assert!(render("0,0,0", "9,9,9", r"{\rOther}Margins") == own);
}

#[test]
fn event_margins_are_read_as_libass_integers() {
    let style = "100,0,0";
    let text = "{\\an1}Margins";
    let from_style = render(style, "0,0,0", text);
    for zero in ["00", "+0", "-0", "x", "", "0.9"] {
        assert_eq!(
            render(style, &format!("{zero},0,0"), text),
            from_style,
            "event margin {zero:?} reads as 0, so the style margin applies"
        );
    }
    let hundred = render("0,0,0", "100,0,0", text);
    for value in ["0100", "100.9", "+100", "&H64", "0x64", " 100"] {
        assert_eq!(
            render("0,0,0", &format!("{value},0,0"), text),
            hundred,
            "event margin {value:?} reads as 100"
        );
    }
}

#[test]
fn style_margins_are_read_as_libass_integers() {
    let text = "{\\an1}Margins";
    assert_eq!(
        render("100.7,0,0", "0,0,0", text),
        render("100,0,0", "0,0,0", text)
    );
}

#[test]
fn unknown_style_takes_the_default_style_margins() {
    let script_text = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 1280\nPlayResY: 720\n\n[V4+ Styles]\n{FORMATS}\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,1,300,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Missing,,0,0,0,,Margins\n"
    );
    let script = Script::parse(&script_text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(1280, 720)).expect("renderer");
    let frame = renderer.render_frame(&script, 200).expect("render");
    let known = render("300,0,0", "0,0,0", "{\\an1}Margins");
    assert_eq!(ink(frame.data()), ink(&known));
}

#[test]
fn lines_wrap_to_the_band_between_the_margins() {
    let text = "a line long enough to need two lines in a narrow band";
    let (x0, y0, x1, y1) = ink(&render("0,0,0", "400,400,0", text));
    let (_, wide_y0, _, wide_y1) = ink(&render("0,0,0", "0,0,0", text));
    assert!(
        x0 >= 400 && x1 < 880,
        "wrapped lines stay inside the band ({x0}..{x1})"
    );
    assert!(
        y1 - y0 > (wide_y1 - wide_y0) * 3 / 2,
        "the text wraps onto more lines"
    );
}

#[test]
fn wrap_band_scales_with_play_res() {
    let render_at_half_play_res = |event_margins: &str| {
        let script_text = format!(
            "[Script Info]\nScriptType: v4.00+\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\n{FORMATS}\nStyle: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,2,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,{event_margins},,a longer line that fits\n"
        );
        let script = Script::parse(&script_text).expect("parse");
        let mut renderer =
            Renderer::new(BackendType::Software, RenderContext::new(1280, 720)).expect("renderer");
        let frame = renderer.render_frame(&script, 200).expect("render");
        ink(frame.data())
    };
    let (_, y0, _, y1) = render_at_half_play_res("0,0,0");
    let (x0, band_y0, x1, band_y1) = render_at_half_play_res("200,200,0");
    assert!(
        (300..440).contains(&(x1 - x0)),
        "the line is wider than half the 480 px band and fits in it ({x0}..{x1})"
    );
    assert_eq!(
        band_y1 - band_y0,
        y1 - y0,
        "a line that fits the band is not wrapped"
    );
}
