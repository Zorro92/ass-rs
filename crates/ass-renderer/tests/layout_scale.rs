//! The camera of `\frx` and `\fry` and the reach of `\blur`, which libass
//! measures in pixels of the video that the script was made for.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render a 100 by 50 box with `tags`, in a script for a 640x360 picture and a
/// video of the size `layout`. The frame has the size `(width, height)`.
fn render((width, height): (u32, u32), layout: (u32, u32), tags: &str) -> Vec<u8> {
    let (layout_x, layout_y) = layout;
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nLayoutResX: {layout_x}\nLayoutResY: {layout_y}\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\pos(200,100){tags}\\p1}}m 0 0 l 100 0 100 50 0 50\n",
    );
    let script = Script::parse(&script).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(width, height)).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("render");
    frame.data().to_vec()
}

/// The left, top, right and bottom of what has at least the alpha `least`, in
/// a frame `width` pixels wide.
fn extent(frame: &[u8], width: u32, least: u8) -> [u32; 4] {
    let mut extent = [u32::MAX, u32::MAX, 0, 0];
    for (i, pixel) in (0..).zip(frame.chunks_exact(4)) {
        if pixel[3] >= least {
            let (x, y) = (i % width, i / width);
            extent = [
                extent[0].min(x),
                extent[1].min(y),
                extent[2].max(x + 1),
                extent[3].max(y + 1),
            ];
        }
    }
    extent
}

#[test]
fn a_tilt_looks_the_same_in_a_larger_frame() {
    let tags = r"\org(320,180)\frx50\fry40";
    let small = extent(&render((640, 360), (640, 360), tags), 640, 128);
    let large = extent(&render((1920, 1080), (640, 360), tags), 1920, 128);
    for (small, large) in small.into_iter().zip(large) {
        assert!((small * 3).abs_diff(large) <= 3, "{small} and {large}");
    }
}

#[test]
fn a_tilt_is_flatter_in_a_script_for_a_smaller_video() {
    let height = |layout| {
        let frame = render((640, 360), layout, r"\org(200,100)\frx60\fscy400");
        let [_, top, _, bottom] = extent(&frame, 640, 128);
        bottom - top
    };
    assert!(height((320, 180)) < height((640, 360)));
    assert!(height((640, 360)) < height((1280, 720)));
}

#[test]
fn blur_reaches_as_far_as_in_the_video_on_each_axis() {
    let halo = |layout| {
        let [left, top, ..] = extent(&render((640, 360), layout, r"\blur8"), 640, 8);
        (200 - left, 100 - top)
    };
    let (across, down) = halo((640, 360));
    assert_eq!(across, down);
    let (wide, same) = halo((320, 360));
    assert_eq!(same, down);
    assert!(wide > across * 3 / 2, "{wide} from {across}");
    let (same, high) = halo((640, 180));
    assert_eq!(same, across);
    assert_eq!(high, wide);
}

/// Render a bordered, blurred and tilted box in a script for a 320x180
/// picture, whose border is not scaled with the picture, on a 640x360 frame.
fn render_for(layout: &str, video: Option<(u32, u32)>, aspect: f32) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 320\nPlayResY: 180\nScaledBorderAndShadow: no\n{layout}\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\an5\\bord5\\blur4\\frx40\\p1}}m 0 0 l 100 0 100 50 0 50\n",
    );
    let script = Script::parse(&script).expect("parse");
    let mut context = RenderContext::new(640, 360);
    if let Some((x, y)) = video {
        context.set_storage_resolution(x, y);
    }
    context.set_pixel_aspect_ratio(aspect);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("render");
    frame.data().to_vec()
}

#[test]
fn a_video_of_unknown_size_is_as_large_as_the_script_says() {
    let unknown = render_for("", None, 0.0);
    assert!(unknown == render_for("LayoutResX: 320\nLayoutResY: 180\n", None, 0.0));
    assert!(unknown == render_for("", Some((320, 180)), 0.0));
    assert!(unknown == render_for("", Some((0, 180)), 0.0));
    assert!(unknown != render_for("", Some((640, 360)), 0.0));
}

#[test]
fn a_video_of_unknown_size_has_the_shape_of_the_frame_and_its_pixels() {
    assert!(render_for("", None, 2.0) == render_for("", Some((160, 180)), 2.0));
    assert!(render_for("", None, 0.5) == render_for("", Some((320, 90)), 0.5));
}
