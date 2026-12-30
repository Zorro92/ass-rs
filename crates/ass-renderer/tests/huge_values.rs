//! Values far beyond anything a script needs draw what fits or nothing at
//! all. They must not overflow, take the memory of a glyph that size, or
//! keep a frame from being drawn.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const HUGE: [&str; 6] = ["40000", "9999999", "3e9", "1e16", "1e38", "1e300"];

/// The fields of the default style that hold numbers.
const STYLE: [(&str, &str); 17] = [
    ("Fontsize", "60"),
    ("PrimaryColour", "&H00FFFFFF"),
    ("OutlineColour", "&H00804020"),
    ("BackColour", "&H00206080"),
    ("Bold", "0"),
    ("Italic", "0"),
    ("ScaleX", "100"),
    ("ScaleY", "100"),
    ("Spacing", "0"),
    ("Angle", "0"),
    ("BorderStyle", "1"),
    ("Outline", "2"),
    ("Shadow", "2"),
    ("Alignment", "5"),
    ("MarginL", "10"),
    ("MarginV", "10"),
    ("Encoding", "1"),
];

/// A script with the event `line` in a style with the field `changed`, over a
/// second event that must be drawn whatever happens to the first.
fn script(info: &str, changed: (&str, &str), line: &str) -> String {
    let names = STYLE.map(|(name, _)| name).join(",");
    let values = |border_style: &'static str| {
        STYLE.map(|(name, value)| match name {
            _ if name == changed.0 => changed.1,
            "BorderStyle" => border_style,
            _ => value,
        })
    };
    let (default, boxed) = (values("1").join(","), values("3").join(","));
    let mark = STYLE.map(|(_, value)| value).join(",");
    format!(
        "[Script Info]\n{info}\n\n[V4+ Styles]\nFormat: Name,Fontname,{names}\nStyle: Default,Arial,{default}\nStyle: Box,Arial,{boxed}\nStyle: Mark,Arial,{mark}\n\n[Events]\nFormat: Layer, Start, End, Style, MarginL, MarginR, MarginV, Effect, Text\nDialogue: {line}\nDialogue: 1,0:00:00.00,0:00:10.00,Mark,0,0,0,,{{\\an7\\pos(0,0)\\p1\\bord0\\shad0\\c&H0000FF&}}m 0 0 l 9 0 9 9 0 9\n"
    )
}

/// The frame of `script` after five seconds.
fn render_script(script: &str) -> Vec<u8> {
    let parsed = Script::parse(script).expect("parse");
    let context = RenderContext::new(640, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&parsed, 500).expect("render");
    frame.data().to_vec()
}

/// The frame with `line` as the first event, checked for the second one.
fn render_line(changed: (&str, &str), line: &str) -> Vec<u8> {
    let frame = render_script(&script("PlayResX: 640\nPlayResY: 360", changed, line));
    let (name, value) = changed;
    assert_eq!(
        frame[..4],
        [255, 0, 0, 255],
        "{name}{value} {line}: no mark"
    );
    frame
}

/// The frame with `text` shown for ten seconds.
fn render(text: &str) -> Vec<u8> {
    let line = format!("0,0:00:00.00,0:00:10.00,Default,0,0,0,,{text}");
    render_line(("", ""), &line)
}

#[test]
fn huge_tag_values_do_no_harm() {
    for tag in [
        "fs", "fscx", "fscy", "fsp", "bord", "xbord", "ybord", "shad", "xshad", "yshad", "blur",
        "be", "fax", "fay", "frx", "fry", "frz", "pbo", "p", "b", "k", "kf", "kt",
    ] {
        for value in HUGE {
            render(&format!(r"{{\{tag}{value}}}Text"));
            render(&format!(r"{{\{tag}-{value}}}Text"));
        }
    }
}

#[test]
fn huge_values_do_no_harm_to_other_kinds_of_text() {
    for tag in ["fs", "fscx", "fscy", "fsp", "bord", "shad", "fax"] {
        for value in HUGE {
            for other in [
                r"\rBox",
                r"\frx40\fry30",
                r"\frz30\blur5",
                r"\kf500\u1",
                r"\clip(m 0 0 l 300 0 300 300)",
                r"\iclip(0,0,100,100)",
            ] {
                render(&format!(r"{{{other}\{tag}{value}}}Text"));
            }
        }
    }
}

#[test]
fn huge_places_do_no_harm() {
    for value in HUGE {
        for sign in ["", "-"] {
            for tag in ["pos", "org", "clip", "iclip", "move"] {
                let args = match tag {
                    "pos" | "org" => format!("{sign}{value},100"),
                    "move" => format!("0,0,{sign}{value},{value},0,{value}"),
                    _ => format!("{sign}{value},0,{value},{sign}{value}"),
                };
                render(&format!(r"{{\frz20\{tag}({args})}}Text"));
            }
            render(&format!(r"{{\t(0,{sign}{value},{value},\frz90)}}Text"));
            render(&format!(r"{{\fad({sign}{value},{value})}}Text"));
        }
    }
}

#[test]
fn huge_drawings_do_no_harm() {
    for value in HUGE {
        for tags in ["", r"\blur3", r"\bord5\frz20", r"\fscx5000", r"\p5"] {
            let drawing =
                format!("m 0 0 l {value} 0 {value} {value} 0 -{value} b 0 {value} 9 9 1 1");
            render(&format!(r"{{\p1{tags}}}{drawing}"));
            render(&format!(r"{{{tags}\clip({drawing})}}Text"));
        }
    }
}

#[test]
fn huge_style_values_do_no_harm() {
    for (name, _) in STYLE {
        for value in HUGE {
            for value in [value, &format!("-{value}")] {
                for style in ["Default", "Box"] {
                    let line = format!("0,0:00:00.00,0:00:10.00,{style},0,0,0,,Text");
                    render_line((name, value), &line);
                }
            }
        }
    }
}

#[test]
fn huge_event_fields_do_no_harm() {
    for value in HUGE {
        for value in [value, &format!("-{value}")] {
            for line in [
                format!("{value},0:00:00.00,0:00:10.00,Default,0,0,0,,Text"),
                format!("0,{value}:00:00.00,{value}:00:10.00,Default,0,0,0,,Text"),
                format!("0,0:00:00.00,{value}:00:10.00,Default,0,0,0,,{{\\fad(9,9)}}Text"),
                format!("0,0:00:00.00,0:00:10.00,Default,{value},{value},{value},,Text"),
                format!("0,0:00:00.00,0:00:10.00,Default,0,0,0,Banner;{value};1;{value},Text"),
                format!("0,0:00:00.00,0:00:10.00,Default,0,0,0,Scroll up;{value};-{value};9;{value},Text"),
            ] {
                render_line(("", ""), &line);
            }
        }
    }
}

#[test]
fn huge_script_sizes_do_no_harm() {
    let line = "0,0:00:00.00,0:00:10.00,Default,0,0,0,,Text";
    for value in HUGE {
        for value in [value, &format!("-{value}")] {
            for info in [
                format!("PlayResX: {value}"),
                format!("PlayResY: {value}"),
                format!("PlayResX: {value}\nPlayResY: {value}"),
                format!("LayoutResX: {value}\nLayoutResY: 1"),
                format!("LayoutResX: 1\nLayoutResY: {value}\nPlayResX: 1\nPlayResY: 1"),
            ] {
                render_script(&script(&info, ("", ""), line));
            }
        }
    }
}

/// A script much smaller than the picture scales every value up.
#[test]
fn a_tiny_script_size_does_no_harm() {
    for tag in ["fs9", "blur100", "be100", "bord100", "shad100", "fsp100"] {
        let line = format!("0,0:00:00.00,0:00:10.00,Default,0,0,0,,{{\\{tag}}}Text");
        render_script(&script(
            "PlayResX: 1\nPlayResY: 1",
            ("Fontsize", "1"),
            &line,
        ));
    }
}

/// What is left of a huge letter in the frame is still drawn: here the frame
/// lies inside its stem.
#[test]
fn a_letter_larger_than_the_frame_covers_it() {
    let frame = render(r"{\an7\pos(-800,-3000)\bord0\shad0\fs9000}I");
    let white = frame.chunks(4).filter(|pixel| **pixel == [255; 4]).count();
    assert_eq!(white, 640 * 360 - 81);
}

/// Two bars of 239,000 pixels in a row, the first of them far to the left of
/// the frame and the second one across it.
#[test]
fn a_bar_shows_after_the_same_one_out_of_sight() {
    let bar = "m 0 0 l 239000 0 239000 60 0 60";
    let frame = render(&format!(
        r"{{\an2\pos(-110000,200)\bord0\shad0\p1}}{bar}{{\p0}}{{\p1}}{bar}"
    ));
    let white = frame.chunks(4).filter(|pixel| **pixel == [255; 4]).count();
    assert_eq!(white, 640 * 58);
    for (y, alpha) in [(139, 4), (140, 252), (199, 251), (200, 2)] {
        let row = &frame[y * 640 * 4..(y + 1) * 640 * 4];
        assert!(
            row.chunks_exact(4).all(|pixel| pixel == [alpha; 4]),
            "row {y}"
        );
    }
}

/// Such a border is not drawn, nor its shadow, but the text is still one with a
/// border: it stays sharp.
#[test]
fn text_with_a_border_too_wide_to_be_drawn_is_not_blurred() {
    let plain = render(r"{\bord0\shad0}Text");
    for effect in ["", r"\be3", r"\blur3", r"\shad5", r"\shad5\blur3"] {
        let wide = render(&format!(r"{{\bord99999999{effect}}}Text"));
        assert!(wide == plain, "{effect}");
    }
}
