//! `\clip` and `\iclip` rectangles inside a `\t`: as in libass, the event's
//! rectangle, at first the whole frame, moves towards each target in the
//! order of the text, and is cut to whole script pixels after every step.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render `text` in an event of ten seconds, `time_cs` after its start.
fn render(text: &str, time_cs: u32) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,80,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,3,2,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:05.00,0:00:15.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(640, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 500 + time_cs);
    frame.expect("render").data().to_vec()
}

/// A drawing that fills the frame, so that every pixel shows the clip.
fn fill(tags: &str, time_cs: u32) -> Vec<u8> {
    let text = format!(r"{{\an7\pos(0,0)\bord0\shad0{tags}\p1}}m 0 0 l 640 0 640 360 0 360");
    render(&text, time_cs)
}

/// Require `animated` to clip like the plain `clip` tag at `time_cs`.
fn assert_clips(animated: &str, time_cs: u32, clip: &str) {
    let want = fill(clip, time_cs);
    let drawn = want.chunks_exact(4).filter(|pixel| pixel[3] > 0).count();
    assert!(0 < drawn && drawn < 640 * 360, "{clip} cuts all or nothing");
    let got = fill(animated, time_cs);
    assert!(got == want, "{animated} at {time_cs} cs is not {clip}");
}

#[test]
fn a_clip_moves_in_from_the_edges_of_the_frame() {
    let tags = r"\t(1000,2000,\clip(200,100,300,160))";
    assert!(fill(tags, 0) == fill("", 0), "clipped before it starts");
    assert_clips(tags, 125, r"\clip(50,25,555,310)");
    assert_clips(tags, 150, r"\clip(100,50,470,260)");
    assert_clips(tags, 200, r"\clip(200,100,300,160)");
    assert_clips(tags, 900, r"\clip(200,100,300,160)");
}

#[test]
fn a_clip_moves_from_the_rectangle_before_it() {
    let tags = r"\clip(100,100,120,200)\t(0,1000,\clip(100,100,500,300))";
    assert_clips(tags, 0, r"\clip(100,100,120,200)");
    assert_clips(tags, 50, r"\clip(100,100,310,250)");
}

/// The usual wipe: an empty rectangle opens over the text.
#[test]
fn a_wipe_starts_with_nothing() {
    let tags = r"\clip(0,0,0,360)\t(0,1000,\clip(0,0,640,360))";
    assert!(fill(tags, 0).iter().all(|&byte| byte == 0));
    assert_clips(tags, 25, r"\clip(0,0,160,360)");
}

#[test]
fn a_clip_follows_the_acceleration() {
    let tags = r"\t(0,1000,2,\clip(200,100,300,160))";
    assert_clips(tags, 50, r"\clip(50,25,555,310)");
}

/// Two animations run one after the other in the text, whatever their times.
#[test]
fn animated_clips_add_up_in_the_order_of_the_text() {
    let tags = r"\t(0,1000,\clip(200,100,300,160))\t(0,2000,\clip(0,0,640,360))";
    assert_clips(tags, 50, r"\clip(75,37,512,285)");
    assert_clips(tags, 100, r"\clip(100,50,470,260)");
}

/// 0.5 of the way from 0, 0, 640, 360 to 25, 15, 101, 51 is 12.5, 7.5, 370.5,
/// 205.5; half of what is left of it after the cut is 6, 3, 185, 102.
#[test]
fn corners_are_cut_to_whole_script_pixels_at_every_step() {
    let once = r"\t(0,1000,\clip(25,15,101,51))";
    assert_clips(once, 50, r"\clip(12,7,370,205)");
    let twice = format!(r"{once}\t(0,1000,\clip(0,0,1,0))");
    assert_clips(&twice, 50, r"\clip(6,3,185,102)");
}

/// The cut is towards zero: half of the way from 0 to -5 is -2, and half of
/// the way from there to 102 is 50.
#[test]
fn negative_corners_are_cut_towards_zero() {
    let tags = r"\t(0,1000,\clip(-5,0,640,360))\t(0,1000,\clip(102,0,640,360))";
    assert_clips(tags, 50, r"\clip(50,0,640,360)");
}

/// Which side is kept changes at once, even before the animation starts.
#[test]
fn an_animated_clip_keeps_its_own_side_from_the_start() {
    let tags = r"\clip(100,100,200,200)\t(1000,2000,\iclip(300,100,400,200))";
    assert_clips(tags, 0, r"\iclip(100,100,200,200)");
    assert_clips(tags, 150, r"\iclip(200,100,300,200)");
    let back = r"\iclip(100,100,200,200)\t(1000,2000,\clip(300,100,400,200))";
    assert_clips(back, 0, r"\clip(100,100,200,200)");
}

#[test]
fn a_plain_clip_replaces_the_animations_before_it() {
    let tags = r"\t(0,1000,\iclip(0,0,10,10))\clip(100,100,200,200)";
    assert_clips(tags, 50, r"\clip(100,100,200,200)");
}

/// A drawing cannot move: it clips from the start, and the first one wins.
#[test]
fn a_clip_drawing_in_a_transform_applies_at_once() {
    let shape = "m 100 100 l 300 100 200 250";
    let tags = format!(r"\t(1000,2000,\clip({shape}))\clip(m 0 0 l 50 0 50 50)");
    assert_clips(&tags, 0, &format!(r"\clip({shape})"));
    let inverse = format!(r"\t(1000,2000,\iclip({shape}))");
    assert_clips(&inverse, 0, &format!(r"\iclip({shape})"));
}

#[test]
fn an_animated_clip_goes_with_other_animated_tags() {
    let tags = r"\t(0,1000,\frz90\clip(0,100,640,200))";
    assert_clips(tags, 50, r"\frz45\clip(0,50,640,280)");
    assert_clips(
        r"\t(0,1000,\clip(0,100,640,200)\frz45)",
        50,
        r"\frz45\clip(0,50,640,280)",
    );
}

/// The rectangle belongs to the event: it holds for the text before the tag
/// and is not reset by `\r`.
#[test]
fn an_animated_clip_holds_for_the_whole_event() {
    let want = render(r"{\pos(320,180)\clip(0,0,470,190)}Who{\b1}le", 50);
    assert!(want != render(r"{\pos(320,180)}Who{\b1}le", 50));
    let clip = r"\t(0,1000,\clip(0,0,300,20))";
    let late = render(&format!(r"{{\pos(320,180)}}Who{{{clip}}}le"), 50);
    assert!(late == want, "text before the clip");
    let reset = render(&format!(r"{{\pos(320,180){clip}}}Who{{\r}}le"), 50);
    assert!(reset == want, "text after a reset");
}
