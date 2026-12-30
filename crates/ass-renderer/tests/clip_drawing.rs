//! `\clip` and `\iclip` with a drawing cut the event to the shape, as in
//! libass (`blend_vector_clip`): each pixel is multiplied by the shape's
//! coverage, or by what the shape leaves uncovered for `\iclip`.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::coverage::{composite_bitmap, RenderBitmap};
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;
const H: usize = 360;

/// A rectangle of 250..390 by 160..200, as a drawing and as clip corners.
const BOX: &str = "m 250 160 l 390 160 390 200 250 200";
const CORNERS: &str = "250,160,390,200";

/// Render `text`, which starts with an override block, in a frame `scale`
/// times the script's size.
fn render_at(text: &str, scale: usize) -> Vec<u8> {
    let source = scene(text);
    let script = Script::parse(&source).expect("parse");
    let context = RenderContext::new((W * scale) as u32, (H * scale) as u32);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("render");
    frame.data().to_vec()
}

fn scene(text: &str) -> String {
    format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,80,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,3,2,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    )
}

fn render(tags: &str) -> Vec<u8> {
    render_at(&format!("{{{tags}}}Clipped"), 1)
}

/// The box drawing in libass 0.17.5 has one extra row of coverage 1
/// in columns 265..377. The very wide drawing has 254 on its last row.
/// Replace just that span of the rectangle reference, before blending.
fn with_edge(
    mut frame: Vec<u8>,
    style: &str,
    columns: std::ops::Range<usize>,
    y: usize,
    mask: u16,
) -> Vec<u8> {
    let (left, right) = (columns.start, columns.end);
    let text = format!(r"{{{style}\clip({left},{y},{right},{})}}Clipped", y + 1);
    let source = scene(&text);
    let script = Script::parse(&source).expect("parse");
    let mut renderer = Renderer::new(
        BackendType::Software,
        RenderContext::new(W as u32, H as u32),
    )
    .expect("renderer");
    frame[4 * (y * W + left)..4 * (y * W + right)].fill(0);
    for mut bitmap in renderer
        .render_frame_bitmaps(&script, 100)
        .expect("bitmaps")
    {
        let RenderBitmap::Coverage { coverage, .. } = &mut bitmap else {
            panic!("text coverage")
        };
        for byte in std::sync::Arc::make_mut(coverage) {
            *byte = ((u16::from(*byte) * mask + 255) >> 8) as u8;
        }
        composite_bitmap(&mut frame, W as u32, H as u32, &bitmap);
    }
    frame
}

fn is_blank(frame: &[u8]) -> bool {
    frame.iter().all(|&byte| byte == 0)
}

/// Every way a layer is drawn: cached glyphs, blur, edge blur, underline.
const STYLES: [&str; 5] = [r"\b1", r"\blur3", r"\be2", r"\u1", r"\blur2\kf50"];

#[test]
fn a_box_drawing_clips_like_the_same_rectangle() {
    for style in STYLES {
        for clip in ["clip", "iclip"] {
            let drawn = render(&format!(r"{style}\{clip}({BOX})"));
            let cornered = render(&format!(r"{style}\{clip}({CORNERS})"));
            assert!(!is_blank(&drawn), "{style} {clip} drew nothing");
            let mask = if clip == "clip" { 1 } else { 254 };
            let cornered = with_edge(cornered, style, 265..377, 200, mask);
            assert!(drawn == cornered, "{style} {clip}");
        }
    }
}

/// `\clip(N,...)` divides the drawing's coordinates by `2^(N-1)`, as `\pN`
/// does, and the frame's scale multiplies them.
#[test]
fn a_clip_drawing_is_scaled_by_its_level_and_the_frame() {
    let doubled = "m 500 320 l 780 320 780 400 500 400";
    assert!(render(&format!(r"\clip(2,{doubled})")) == render(&format!(r"\clip({BOX})")));
    let drawn = render_at(&format!(r"{{\clip({BOX})}}Clipped"), 2);
    assert!(drawn == render_at(&format!(r"{{\clip({CORNERS})}}Clipped"), 2));
}

/// Along the diagonal of a triangle, `\clip` and `\iclip` share each pixel
/// between them, up to the rounding of the two products.
#[test]
fn the_two_clips_add_up_to_the_whole_text() {
    let shape = "m 150 100 l 500 100 150 260";
    let whole = render(r"\bord0\shad0");
    let kept = render(&format!(r"\bord0\shad0\clip({shape})"));
    let rest = render(&format!(r"\bord0\shad0\iclip({shape})"));
    let mut shared = 0;
    for ((&all, &a), &b) in whole.iter().zip(&kept).zip(&rest) {
        let sum = i32::from(a) + i32::from(b);
        assert!((sum - i32::from(all)).abs() <= 2, "{a} + {b} is not {all}");
        shared += usize::from(a > 0 && b > 0);
    }
    assert!(shared > 100, "the edge should be anti-aliased");
}

#[test]
fn a_drawing_and_a_rectangle_clip_together() {
    let both = render(&format!(r"\clip({BOX})\clip(300,100,500,300)"));
    assert!(both == with_edge(render(r"\clip(300,160,390,200)"), "", 300..377, 200, 1));
}

#[test]
fn the_first_clip_drawing_holds_for_the_whole_event() {
    let want = render_at(&format!(r"{{\b1\clip({BOX})}}Clip{{\b1}}ped"), 1);
    let other = "m 0 0 l 300 0 300 300 0 300";
    let late = render_at(
        &format!(r"{{\b1}}Clip{{\clip({BOX})}}ped{{\iclip({other})}}"),
        1,
    );
    assert!(late == want);
    assert!(
        late != render_at(r"{\b1}Clip{\b1}ped", 1),
        "nothing was cut"
    );
}

/// A shape without an area leaves nothing to `\clip` and everything to
/// `\iclip`; a wrong number of arguments is no clip at all.
#[test]
fn an_empty_shape_keeps_nothing() {
    let whole = render(r"\b1");
    for shape in ["m 0 0", "abc", &format!("0,{BOX}")] {
        assert!(is_blank(&render(&format!(r"\b1\clip({shape})"))), "{shape}");
        assert!(render(&format!(r"\b1\iclip({shape})")) == whole, "{shape}");
    }
    for args in ["()", "(1,2,3)", ""] {
        assert!(render(&format!(r"\b1\clip{args}")) == whole, "{args}");
    }
}

/// A shape that reaches far beyond the frame clips as if cut at its edges.
#[test]
fn a_shape_larger_than_the_frame_clips_the_same() {
    let far = "m -90000 160 l 90000 160 90000 200 -90000 200";
    assert!(
        render(&format!(r"\clip({far})"))
            == with_edge(render(r"\clip(0,160,640,200)"), "", 0..640, 199, 254)
    );
}
