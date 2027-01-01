//! What was read of an event's text is kept for the next frames. A frame drawn
//! with it must match the same frame of a new renderer, whatever else the text
//! was used for before.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::{BackendType, RenderContext, Renderer};

/// A script whose style `Default` has this font `size`, and whose events are the
/// `lines`: start, end, style, effect and text.
fn script(size: u32, lines: &[&str]) -> String {
    let mut script = format!("[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,{size},&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,2,5,10,10,10,1\nStyle: Large,Arial,90,&H0000FFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,20,1,2,2,5,10,10,10,1\n\n[Events]\nFormat: Start, End, Style, Effect, Text\n");
    for line in lines {
        script.push_str(&format!("Dialogue: {line}\n"));
    }
    script
}

fn draw(renderer: &mut Renderer, script: &Script, time: u32) -> Vec<u8> {
    let frame = renderer.render_frame(script, time).expect("frame");
    frame.data().to_vec()
}

fn renderer() -> Renderer {
    Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer")
}

/// Draw the scripts of these `sources` in turn at each of `times`, in
/// centiseconds, with one renderer, and require every frame to match that of a
/// new one and to differ from the one before.
fn assert_frames_are_like_new(sources: &[String], times: &[u32]) {
    let parse = |source| Script::parse(source).expect("parse");
    let scripts: Vec<Script> = sources.iter().map(|source| parse(source)).collect();
    let (mut kept, mut last) = (renderer(), Vec::new());
    for &time in times {
        for (script, source) in scripts.iter().zip(sources) {
            let frame = draw(&mut kept, script, time);
            let new = draw(&mut renderer(), script, time);
            assert!(frame == new, "at {time}: {source}");
            assert!(frame != last, "nothing changed at {time}: {source}");
            last = frame;
        }
    }
}

const DRAWING: &str = r"{\an7\pos(100,100)\fad(1000,1000)\p1}m 0 0 l 300 0 300 200 0 200";

#[test]
fn a_fade_goes_on() {
    for text in [
        DRAWING,
        r"{\fad(1000,1000)}Text",
        r"One {\fad(1000,1000)\1c&HFF&}two",
        r"{\fade(255,0,128,0,1000,2500,4000)}Text\Nwith {\i1}more",
    ] {
        let line = format!("0:00:00.00,0:00:04.00,Default,,{text}");
        assert_frames_are_like_new(&[script(48, &[&line])], &[20, 50, 80, 200, 330, 360]);
    }
}

/// The fade out counts from the end of the event.
#[test]
fn events_with_the_same_text_have_their_own_times() {
    let events = ["0:00:00.00,0:00:04.00", "0:00:01.00,0:00:06.00"];
    let lines = events.map(|times| format!("{times},Default,,{DRAWING}"));
    let script = script(48, &lines.each_ref().map(String::as_str));
    assert_frames_are_like_new(&[script], &[50, 150, 350, 380, 550]);
}

#[test]
fn a_text_moves_with_its_tags() {
    for text in [
        r"{\move(100,100,500,300)}Text",
        r"{\t(\fscx300\frz90)}Text",
        r"Te{\t(0,2000,\1c&HFF&)}xt",
        r"{\k50}One {\kf80}two {\k90}three",
    ] {
        let line = format!("0:00:00.00,0:00:04.00,Default,,{text}");
        assert_frames_are_like_new(&[script(48, &[&line])], &[10, 70, 160]);
    }
}

/// The text moves all the time, but its animations stand still for a while.
#[test]
fn an_animation_starts_and_ends() {
    for tags in [
        r"\t(1000,2000,\fscx300\frz90)",
        r"\t(3000,1000,\1c&HFF&)",
        r"\t(500,1000,\fs90)\t(2000,3000,\fs20)",
        r"\t(1000,0,\frz90)",
    ] {
        let line =
            |times: &str| format!("{times},Default,,{{\\move(100,100,500,300)}}Te{{{tags}}}xt");
        let lines = ["0:00:00.00,0:00:04.00", "0:00:00.50,0:00:03.00"].map(line);
        let script = script(48, &lines.each_ref().map(String::as_str));
        let times = [
            10, 20, 40, 60, 99, 100, 150, 199, 200, 250, 299, 300, 390, 20,
        ];
        assert_frames_are_like_new(&[script], &times);
    }
}

#[test]
fn a_text_is_read_in_each_style() {
    let text = r"{\pos(320,180)\fs+20}Text";
    let line = |times: &str, style: &str| format!("{times},{style},,{text}");
    let first = line("0:00:00.00,0:00:02.00", "Default");
    let both = line("0:00:01.00,0:00:03.00", "Large");
    let script = script(48, &[&first, &both]);
    assert_frames_are_like_new(&[script], &[50, 150, 250]);
}

/// The text of a banner is not broken into lines.
#[test]
fn a_text_is_read_again_for_a_banner() {
    let text = "A text that is much too long for a single line of this frame";
    let line = |times: &str, effect: &str| format!("{times},Default,{effect},{text}");
    let first = line("0:00:00.00,0:00:01.00", "");
    let banner = line("0:00:01.00,0:00:09.00", "Banner;5");
    let last = line("0:00:09.00,0:00:10.00", "");
    let script = script(48, &[&first, &banner, &last]);
    assert_frames_are_like_new(&[script], &[50, 400, 950]);
}

#[test]
fn a_text_is_read_again_for_another_script() {
    let texts = [r"{\fs+20}Text", r"{\rLarge}Text{\r\fs+20}Text", "Text"];
    for text in texts {
        let line = format!("0:00:00.00,0:00:04.00,Default,,{text}");
        let scripts = [48, 70].map(|size| script(size, &[&line]));
        assert_frames_are_like_new(&scripts, &[50, 60]);
    }
}

#[test]
fn the_texts_of_the_last_script_are_not_kept() {
    let sources = [100_000, 10].map(|length| {
        let line = format!("0:00:00.00,0:00:04.00,Default,,{{{}}}", "-".repeat(length));
        script(48, &[&line])
    });
    let mut renderer = renderer();
    let usage = sources.map(|source| {
        draw(&mut renderer, &Script::parse(&source).expect("parse"), 10);
        renderer.cache_usage().masks
    });
    assert!(usage[0] > 100_000 && usage[1] < 10_000, "{usage:?}");
}
