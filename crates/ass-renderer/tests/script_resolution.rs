//! Script resolution headers rendered the way libass does: PlayRes defaults,
//! the `ScaledBorderAndShadow` default, and what `LayoutResX/Y` does and does
//! not change.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const FORMATS: &str = "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding";

/// A renderer for a 1280×720 frame of a video of the same size.
fn renderer() -> Renderer {
    let mut context = RenderContext::new(1280, 720);
    context.set_storage_resolution(1280, 720);
    Renderer::new(BackendType::Software, context).expect("renderer")
}

/// Render `text` at 2 s on a 1280×720 frame. `info` is the `[Script Info]`
/// body; the style has a 4-unit border and font size `size`.
fn render(info: &str, size: u32, text: &str) -> Vec<u8> {
    let script_text = format!(
        "[Script Info]\nScriptType: v4.00+\n{info}\n\n[V4+ Styles]\n{FORMATS}\nStyle: Default,Arial,{size},&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,4,0,5,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script_text).expect("parse");
    let mut renderer = renderer();
    renderer
        .render_frame(&script, 200)
        .expect("render")
        .data()
        .to_vec()
}

/// Fully opaque black pixels: the border ring around white text.
fn ring(data: &[u8]) -> usize {
    data.chunks_exact(4)
        .filter(|px| px[3] >= 250 && px[0] <= 5)
        .count()
}

/// Centre of the bounding box of covered pixels.
fn centre(data: &[u8]) -> (f32, f32) {
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (i, px) in data.chunks_exact(4).enumerate() {
        if px[3] > 0 {
            let (x, y) = (i % 1280, i / 1280);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0)
}

#[test]
fn borders_are_unscaled_unless_scaled_border_and_shadow_is_set() {
    let play = "PlayResX: 640\nPlayResY: 360";
    let unscaled = ring(&render(play, 40, "RING"));
    let scaled = ring(&render(
        &format!("{play}\nScaledBorderAndShadow: yes"),
        40,
        "RING",
    ));
    let explicit_no = ring(&render(
        &format!("{play}\nScaledBorderAndShadow: no"),
        40,
        "RING",
    ));
    assert_eq!(unscaled, explicit_no, "the default must be \"no\"");
    assert!(
        scaled * 2 > unscaled * 3,
        "scaled borders are twice as wide here ({scaled} vs {unscaled} ring pixels)"
    );
}

#[test]
fn custom_event_format_defaults_to_scaled_borders() {
    let script_text = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\n{FORMATS}\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,4,0,5,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,RING\n"
    );
    let script = Script::parse(&script_text).expect("parse");
    let mut renderer = renderer();
    let custom = renderer
        .render_frame(&script, 200)
        .expect("render")
        .data()
        .to_vec();
    let scaled = render(
        "PlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes",
        40,
        "RING",
    );
    assert_eq!(ring(&custom), ring(&scaled));
}

#[test]
fn missing_playres_defaults_like_libass() {
    let (x, y) = centre(&render("", 20, "{\\pos(192,144)}MID"));
    assert!(
        (x - 640.0).abs() < 3.0 && (y - 360.0).abs() < 3.0,
        "384x288 default: ({x}, {y})"
    );
    let (x, y) = centre(&render("PlayResY: 720", 20, "{\\pos(480,360)}MID"));
    assert!(
        (x - 640.0).abs() < 3.0 && (y - 360.0).abs() < 3.0,
        "960x720 from Y: ({x}, {y})"
    );
    let (x, y) = centre(&render("PlayResX: 640", 20, "{\\pos(320,240)}MID"));
    assert!(
        (x - 640.0).abs() < 3.0 && (y - 360.0).abs() < 3.0,
        "640x480 from X: ({x}, {y})"
    );
}

#[test]
fn layout_res_does_not_rescale_text_or_positions() {
    let play = "PlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes";
    let text = "{\\pos(320,180)}LAYOUT";
    let plain = render(play, 40, text);
    let with_layout = render(
        &format!("{play}\nLayoutResX: 1280\nLayoutResY: 720"),
        40,
        text,
    );
    assert!(plain == with_layout);
}

#[test]
fn layout_res_scales_unscaled_borders() {
    let play = "PlayResX: 640\nPlayResY: 360";
    let storage = ring(&render(play, 40, "RING"));
    let layout = ring(&render(
        &format!("{play}\nLayoutResX: 640\nLayoutResY: 360"),
        40,
        "RING",
    ));
    let scaled = ring(&render(
        &format!("{play}\nScaledBorderAndShadow: yes"),
        40,
        "RING",
    ));
    assert!(
        layout * 2 > storage * 3,
        "{layout} vs {storage} ring pixels"
    );
    assert!(
        layout.abs_diff(scaled) * 20 <= scaled,
        "{layout} vs {scaled} ring pixels"
    );
}

/// Render one line on a 1280×720 frame with the given style border width.
fn render_bordered(info: &str, outline: u32, text: &str) -> (Vec<u8>, (u32, u32)) {
    let script_text = format!(
        "[Script Info]\nScriptType: v4.00+\n{info}\n\n[V4+ Styles]\n{FORMATS}\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,{outline},0,5,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script_text).expect("parse");
    let mut renderer = renderer();
    let data = renderer
        .render_frame(&script, 200)
        .expect("render")
        .data()
        .to_vec();
    let context = renderer.context();
    (data, (context.playback_res_x(), context.playback_res_y()))
}

#[test]
fn scaled_and_layout_border_scales_match_when_equal() {
    let scaled = render_bordered(
        "PlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes",
        2,
        "RING",
    );
    let layout = render_bordered(
        "PlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: no\nLayoutResX: 640\nLayoutResY: 360",
        2,
        "RING",
    );
    assert!(scaled.0 == layout.0);
}

#[test]
fn drawing_blur_and_border_use_the_layout_scale() {
    let square = "m 0 0 l 100 0 100 100 0 100";
    let play = "PlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: no";
    let layout = format!("{play}\nLayoutResX: 640\nLayoutResY: 360");
    let draw = |info: &str, tags: &str| {
        render_bordered(
            info,
            0,
            &format!("{{\\an7\\pos(100,100){tags}\\p1}}{square}"),
        )
        .0
    };
    assert!(draw(&layout, "\\blur4") == draw(play, "\\blur8"));
    assert!(draw(&layout, "\\bord6") == draw(play, "\\bord12"));
    assert!(draw(&layout, "\\bord6") != draw(play, "\\bord6"));
}

#[test]
fn wrap_style_header_is_still_read() {
    let text = "this line is long enough that the default wrap style must break it";
    let height = |info: &str| {
        let data = render_bordered(info, 0, text).0;
        let rows: Vec<usize> = data
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, px)| px[3] > 0)
            .map(|(i, _)| i / 1280)
            .collect();
        rows.iter().max().unwrap_or(&0) - rows.iter().min().unwrap_or(&0)
    };
    let play = "PlayResX: 640\nPlayResY: 360";
    assert!(height(&format!("{play}\nWrapStyle: 2")) * 3 < height(play) * 2);
}

#[test]
fn renderer_context_reports_the_defaulted_playres() {
    assert_eq!(render_bordered("", 0, "x").1, (384, 288));
    assert_eq!(render_bordered("PlayResX: 1280", 0, "x").1, (1280, 1024));
}

#[test]
fn scaled_script_matches_the_same_script_written_at_frame_size() {
    let small = render(
        "PlayResX: 512\nPlayResY: 288\nScaledBorderAndShadow: yes",
        32,
        "{\\an7\\pos(80,80)\\bord2\\shad2}SCALE",
    );
    let frame = render(
        "PlayResX: 1280\nPlayResY: 720\nScaledBorderAndShadow: yes",
        80,
        "{\\an7\\pos(200,200)\\bord5\\shad5}SCALE",
    );
    assert!(small == frame);
}
