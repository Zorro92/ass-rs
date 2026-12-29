//! A rectangular `\clip` crops text and drawings with hard, whole-pixel edges, as libass
//! crops its bitmaps: inside the rectangle the pixels are exactly the
//! unclipped ones, outside they are empty (and the reverse for `\iclip`).
//! Its corners are whole script pixels, and it holds for the whole event.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: usize = 640;
const H: usize = 360;

fn render(tags: &str) -> Vec<u8> {
    render_line(tags, "Clipped")
}

fn render_line(tags: &str, body: &str) -> Vec<u8> {
    render_at(tags, body, 1.0)
}

/// The size of a frame `scale` times the script's.
fn frame_size(scale: f32) -> (usize, usize) {
    ((W as f32 * scale) as usize, (H as f32 * scale) as usize)
}

/// Render `body` after `tags` in a frame `scale` times the script's size.
fn render_at(tags: &str, body: &str, scale: f32) -> Vec<u8> {
    let (width, height) = frame_size(scale);
    let text = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,80,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,3,2,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\pos(320,180){tags}}}{body}\n"
    );
    let script = Script::parse(&text).expect("parse");
    let context = RenderContext::new(width as u32, height as u32);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    renderer
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

/// Whether pixel `(x, y)` lies in the half-open rectangle `x0..x1`, `y0..y1`.
fn inside((x, y): (usize, usize), (x0, y0, x1, y1): (usize, usize, usize, usize)) -> bool {
    (x0..x1).contains(&x) && (y0..y1).contains(&y)
}

fn assert_cropped(full: &[u8], clipped: &[u8], keep: impl Fn((usize, usize)) -> bool) {
    assert_cropped_in(W, full, clipped, keep);
}

/// Require `clipped` to equal `full` where `keep` holds and to be empty
/// elsewhere, and the clip to cut through ink on both sides. The frames are
/// `width` pixels wide.
fn assert_cropped_in(
    width: usize,
    full: &[u8],
    clipped: &[u8],
    keep: impl Fn((usize, usize)) -> bool,
) {
    let (mut kept, mut cut) = (0, 0);
    for (i, (want, got)) in full
        .chunks_exact(4)
        .zip(clipped.chunks_exact(4))
        .enumerate()
    {
        let at = (i % width, i / width);
        if keep(at) {
            assert_eq!(got, want, "kept pixel {at:?} changed");
            kept += usize::from(want[3] > 0);
        } else {
            assert_eq!(got, [0; 4], "pixel {at:?} outside the clip was drawn");
            cut += usize::from(want[3] > 0);
        }
    }
    assert!(kept > 0 && cut > 0, "the clip should cut through the text");
    assert_eq!(clipped.len(), full.len());
}

#[test]
fn a_clip_keeps_exactly_the_pixels_inside_its_rectangle() {
    let full = render("");
    let clipped = render(r"\clip(250,161,391,200)");
    assert_cropped(&full, &clipped, |at| inside(at, (250, 161, 391, 200)));
}

#[test]
fn a_fraction_of_a_script_pixel_is_dropped() {
    let whole = render(r"\clip(250,160,390,195)");
    assert!(render(r"\clip(250.4,160.6,390.5,195.9)") == whole);
    assert!(render(r"\clip( 250 , 160px,390 ,195)") == whole);
}

#[test]
fn an_inverse_clip_keeps_exactly_the_pixels_outside_it() {
    let full = render("");
    let clipped = render(r"\iclip(250,160,390,200)");
    assert_cropped(&full, &clipped, |at| !inside(at, (250, 160, 390, 200)));
}

#[test]
fn a_clip_crops_a_drawing_the_same_way() {
    let shape = r"m 0 0 b 80 -40 160 40 240 0 l 240 90 b 160 130 80 50 0 90";
    let full = render_line(r"\p1", shape);
    let clipped = render_line(r"\clip(251,160,330,196)\p1", shape);
    assert_cropped(&full, &clipped, |at| inside(at, (251, 160, 330, 196)));
}

/// The clip in force at the end of the text applies to the whole event.
#[test]
fn a_clip_after_the_text_clips_all_of_it() {
    let want = render_line(r"\b0\clip(250,160,390,200)", r"Clip{\b0}ped");
    let late = render_line(r"\b0", r"Clip{\clip(250,160,390,200)}ped");
    assert!(late == want, "a clip between the letters");
    let last = render_line(
        r"\b0\iclip(0,0,300,170)",
        r"Clip{\clip(250,160,390,200)}ped",
    );
    assert!(last == want, "the last of two clips");
    let end = render_line(r"\b0", r"Clipped{\clip(250,160,390,200)}");
    let whole = render_line(r"\b0\clip(250,160,390,200)", "Clipped");
    assert!(end == whole, "a clip after the letters");
}

/// Blurred text is cut at whole pixels too, also when the clip's edge falls
/// between two of them on the screen.
#[test]
fn a_clip_crops_blurred_text_the_same_way() {
    let render = |tags: &str| render_at(tags, "Clipped", 1.5);
    let full = render(r"\blur3");
    let clipped = render(r"\blur3\clip(251,161,391,199)");
    let (w, _) = frame_size(1.5);
    assert_cropped_in(w, &full, &clipped, |at| inside(at, (377, 242, 587, 299)));
}
