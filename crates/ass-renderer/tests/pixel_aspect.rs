//! Scripts for a video of another shape than the frame. As in libass, text is
//! laid out in square pixels and stretched sideways to the video's shape, after
//! it is turned. Places, drawings and borders keep their size.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;

/// A 100 by 50 box.
const BOX: &str = r"\p1}m 0 0 l 100 0 100 50 0 50{\p0";

/// What the frame is told about the video.
#[derive(Clone, Copy)]
enum Video {
    Unknown,
    /// The script's `LayoutRes`.
    Layout(u32, u32),
    /// The size of the video's own picture.
    Storage(u32, u32),
    /// The width of its pixels over their height.
    Aspect(f32),
}

/// Render an event at 640x360 in a style with the `BorderStyle` `border`, at
/// 5 s of 10. The shadow is red, the rest white or `\1c`.
fn render_styled(video: Video, border: u32, text: &str) -> Vec<u8> {
    let layout = match video {
        Video::Layout(x, y) => format!("LayoutResX: {x}\nLayoutResY: {y}\n"),
        _ => String::new(),
    };
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\nScaledBorderAndShadow: yes\n{layout}\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,40,&H00FFFFFF,&H00FF0000,&H00FFFFFF,&H000000FF,0,0,0,0,100,100,0,0,{border},0,0,2,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n",
    );
    let script = Script::parse(&script).expect("parse");
    let mut context = RenderContext::new(640, 360);
    match video {
        Video::Storage(x, y) => context.set_storage_resolution(x, y),
        Video::Aspect(aspect) => context.set_pixel_aspect_ratio(aspect),
        Video::Unknown | Video::Layout(..) => {}
    }
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 500).expect("render");
    frame.data().to_vec()
}

fn render(video: Video, text: &str) -> Vec<u8> {
    render_styled(video, 1, text)
}

/// The columns and rows of the pixels that `is_part` of what is measured:
/// left, top, and the right and bottom after the last.
fn extent(frame: &[u8], is_part: impl Fn(&[u8]) -> bool) -> [usize; 4] {
    let mut extent = [usize::MAX, usize::MAX, 0, 0];
    for (i, _) in frame
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, pixel)| is_part(pixel))
    {
        let (x, y) = (i % W, i / W);
        extent = [
            extent[0].min(x),
            extent[1].min(y),
            extent[2].max(x + 1),
            extent[3].max(y + 1),
        ];
    }
    extent
}

/// The extent of what is at least half covered.
fn solid(frame: &[u8]) -> [usize; 4] {
    extent(frame, |pixel| pixel[3] >= 128)
}

fn width([left, _, right, _]: [usize; 4]) -> usize {
    right - left
}

fn assert_near(actual: usize, expected: usize, what: &str) {
    assert!(
        actual.abs_diff(expected) <= 2,
        "{what}: {actual}, not {expected}"
    );
}

#[test]
fn text_takes_the_shape_of_the_video() {
    let text = r"{\an7\pos(100,100)}HILLTOP";
    let square = width(solid(&render(Video::Unknown, text)));
    for (video, expected) in [
        (Video::Layout(1280, 360), square / 2),
        (Video::Layout(320, 360), square * 2),
        (Video::Layout(1920, 1080), square),
        (Video::Storage(1280, 360), square / 2),
        (Video::Storage(320, 180), square),
        (Video::Aspect(0.5), square / 2),
        (Video::Aspect(2.0), square * 2),
    ] {
        let [left, _, right, _] = solid(&render(video, text));
        assert_near(right - left, expected, "width");
        assert!((100..108).contains(&left), "starts at {left}");
    }
}

#[test]
fn the_layout_resolution_wins_over_a_pixel_aspect() {
    let text = "[Script Info]\nPlayResX: 640\nPlayResY: 360\nLayoutResX: 640\nLayoutResY: 360\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,HILLTOP\n";
    let script = Script::parse(text).expect("parse");
    let draw = |aspect: Option<f32>| {
        let mut context = RenderContext::new(640, 360);
        if let Some(aspect) = aspect {
            context.set_pixel_aspect_ratio(aspect);
        }
        let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
        let frame = renderer.render_frame(&script, 500).expect("render");
        frame.data().to_vec()
    };
    assert!(draw(None) == draw(Some(2.0)));
}

#[test]
fn drawings_borders_and_spacing_keep_their_size() {
    let narrow = Video::Layout(1280, 360);
    let drawing = solid(&render(narrow, &format!(r"{{\an7\pos(100,100){BOX}}}")));
    assert_eq!(drawing, [100, 100, 200, 150]);
    let bordered = format!(r"{{\an7\pos(100,100)\bord10{BOX}}}");
    assert_eq!(solid(&render(narrow, &bordered)), [90, 90, 210, 160]);

    let plain = width(solid(&render(narrow, r"{\an7\pos(100,100)}HI")));
    let spaced = width(solid(&render(narrow, r"{\an7\pos(100,100)\fsp40}HI")));
    assert_near(spaced, plain + 40, "spaced letters");
}

/// The box is 200 square pixels wide and 50 high, so on its side it is 200
/// high and 50 wide, half of which is seen.
#[test]
fn runs_turn_before_they_are_stretched() {
    let text = format!(r"{{\an7\pos(300,300)\frz90{BOX}}}");
    let turned = solid(&render(Video::Layout(1280, 360), &text));
    assert_eq!(turned, [300, 100, 325, 300]);
}

#[test]
fn a_shadow_moves_the_centre_by_its_size_on_the_screen() {
    let text = format!(r"{{\an7\pos(300,300)\shad10\4a&HFF&\frz180{BOX}}}");
    let turned = solid(&render(Video::Layout(1280, 360), &text));
    assert_eq!(turned, [180, 230, 280, 280]);
}

#[test]
fn a_syllable_is_swept_over_its_whole_width() {
    let text = r"{\an7\pos(100,100)\u1\kf1000}HHHHHHHH";
    let frame = render(Video::Layout(320, 360), text);
    let [left, _, right, _] = solid(&frame);
    let [_, _, reached, _] = extent(&frame, |pixel| pixel[3] >= 128 && pixel[0] >= 128);
    assert_near(reached, (left + right) / 2, "half sung");
}

#[test]
fn clips_stay_where_they_are() {
    let text = format!(r"{{\an7\pos(100,100)\clip(120,110,150,130){BOX}}}");
    let clipped = solid(&render(Video::Layout(1280, 360), &text));
    assert_eq!(clipped, [120, 110, 150, 130]);
}

#[test]
fn the_box_of_an_event_covers_its_text() {
    let frame = render_styled(Video::Layout(320, 360), 4, r"{\an4\shad5\pos(100,100)}HHHH");
    let text = extent(&frame, |pixel| pixel[1] >= 128);
    let shadow = extent(&frame, |pixel| pixel[3] >= 128);
    assert_near(shadow[0], 95, "left side of the box");
    assert!(
        (4..16).contains(&(shadow[2] - text[2])),
        "{shadow:?} around {text:?}"
    );
}

#[test]
fn a_banner_enters_at_the_edge_of_the_frame() {
    let script = "[Script Info]\nPlayResX: 640\nPlayResY: 360\nLayoutResX: 1280\nLayoutResY: 360\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,Banner;50,{\\p1}m 0 0 l 100 0 100 50 0 50\n";
    let script = Script::parse(script).expect("parse");
    let context = RenderContext::new(640, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 200).expect("render");
    let [left, _, right, _] = solid(frame.data());
    assert_near(left, 600, "left edge after 2 s at 50 ms a pixel");
    assert_eq!(right, 640);
}
