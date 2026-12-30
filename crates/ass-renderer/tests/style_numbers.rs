//! The numbers of a style are read as libass reads them: only the start of a
//! field counts, and sizes that make no sense below zero are zero.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// A style's fields as in a script, but for the font.
#[derive(Clone, Copy)]
struct Style<'a> {
    size: &'a str,
    /// `PrimaryColour` and `OutlineColour`.
    colours: [&'a str; 2],
    /// `ScaleX`, `ScaleY`, `Spacing` and `Angle`.
    shape: &'a str,
    /// `BorderStyle`, `Outline` and `Shadow`.
    border: &'a str,
    alignment: &'a str,
}

const PLAIN: Style<'_> = Style {
    size: "40",
    colours: ["&H00FFFFFF", "&H00000000"],
    shape: "100,100,0,0",
    border: "1,2,2",
    alignment: "5",
};

fn render(style: Style<'_>, text: &str) -> Vec<u8> {
    render_at((320, 180), style, text)
}

/// The frame of `text` in a script of this `width` and `height`.
fn render_at((width, height): (u32, u32), style: Style<'_>, text: &str) -> Vec<u8> {
    let Style {
        size,
        colours: [fill, outline],
        shape,
        border,
        alignment,
    } = style;
    let script = format!(
        "[Script Info]\nPlayResX: {width}\nPlayResY: {height}\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,{size},{fill},&H000000FF,{outline},&H00000000,0,0,0,0,{shape},{border},{alignment},10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(320, 180);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 100).expect("render");
    frame.data().to_vec()
}

fn is_blank(frame: &[u8]) -> bool {
    frame.iter().all(|&byte| byte == 0)
}

/// Assert that both styles draw the same text, and draw it.
fn assert_same(odd: Style<'_>, plain: Style<'_>, what: &str) {
    let (odd, plain) = (render(odd, "gText"), render(plain, "gText"));
    assert!(!is_blank(&plain), "{what}: nothing drawn");
    assert!(odd == plain, "{what}");
}

fn sized(size: &str) -> Style<'_> {
    Style { size, ..PLAIN }
}

fn coloured(colours: [&'static str; 2]) -> Style<'static> {
    Style { colours, ..PLAIN }
}

fn shaped(shape: &str) -> Style<'_> {
    Style { shape, ..PLAIN }
}

fn bordered(border: &str) -> Style<'_> {
    Style { border, ..PLAIN }
}

fn aligned(alignment: &str) -> Style<'_> {
    Style { alignment, ..PLAIN }
}

#[test]
fn a_size_below_zero_is_as_large_as_above() {
    assert_same(sized("-40"), PLAIN, "text");
    let boxed = Style {
        border: "3,2,2",
        ..PLAIN
    };
    let below = Style {
        size: "-40",
        ..boxed
    };
    assert_same(below, boxed, "a box");
}

/// The font says how large that is, whatever the script's resolution is.
#[test]
fn a_size_of_zero_is_drawn_small() {
    let one = Style {
        border: "1,0,0",
        ..sized("0")
    };
    let letter = |resolution, style, text| {
        render_at(resolution, style, &format!("{{\\an7\\pos(0,0)}}{text}g"))
    };
    let zero = letter((320, 180), one, "");
    assert!(!is_blank(&zero), "nothing drawn");
    assert!(zero == letter((640, 360), one, ""));
    for tags in [r"{\fs+5}", r"{\fs0}", r"{\t(\fs+9)}"] {
        assert!(zero == letter((320, 180), one, tags), "{tags}");
    }
    let wide = letter((320, 180), one, r"{\fscx200}");
    assert!(zero != wide);
    let plain = letter((320, 180), PLAIN, "");
    assert!(plain != letter((320, 180), PLAIN, r"{\fs20}"));
    assert!(zero != plain);
}

#[test]
fn what_follows_a_number_does_not_count() {
    assert_same(sized("40pt"), PLAIN, "size");
    assert_same(
        shaped("150%,120%,5px,20deg"),
        shaped("150,120,5,20"),
        "shape",
    );
    assert_same(bordered("1,4px,3px"), bordered("1,4,3"), "border");
}

#[test]
fn a_word_is_zero() {
    assert_same(bordered("1,thick,deep"), bordered("1,0,0"), "border");
    assert!(is_blank(&render(shaped("wide,100,0,0"), "gText")));
}

#[test]
fn nothing_is_smaller_than_zero() {
    assert_same(shaped("100,100,-5,0"), PLAIN, "spacing");
    assert_same(bordered("1,-3,-4"), bordered("1,0,0"), "border");
    let (odd, plain) = (bordered("1,-3,2"), bordered("1,0,2"));
    let border = r"{\ybord4}gText";
    assert!(render(odd, border) == render(plain, border), "one axis");
    for shape in ["-100,100,0,0", "100,-100,0,0"] {
        assert!(is_blank(&render(shaped(shape), "gText")), "{shape}");
        let scaled = render(shaped(shape), r"{\fscx100\fscy100}gText");
        assert!(scaled == render(PLAIN, "gText"), "{shape}, but for a tag");
    }
}

/// Numbers beyond the numpad go on with its columns in the top row.
#[test]
fn every_alignment_is_somewhere_on_the_numpad() {
    for (odd, plain) in [
        ("0", "1"),
        ("-7", "7"),
        ("7.9", "7"),
        ("top", "1"),
        ("12", "9"),
        ("300", "9"),
        ("-2147483648", "2"),
    ] {
        assert_same(aligned(odd), aligned(plain), odd);
    }
}

/// Old scripts have decimal numbers, whose lowest byte is red.
#[test]
fn colours_are_numbers_of_any_kind() {
    let plain = coloured(["&H00804020", "&H400000FF"]);
    for odd in [
        ["&h00804020", "&h400000ff&"],
        ["8405024", "1073742079"],
        ["0x804020", "0X400000FF"],
        ["  &H804020&", "&H1400000FF"],
    ] {
        assert_same(coloured(odd), plain, odd[0]);
    }
    for word in ["", "white", "FFFFFF"] {
        let black = coloured(["&H00000000", "&H000000FF"]);
        assert_same(coloured([word, "255"]), black, word);
    }
}

#[test]
fn a_border_style_can_be_hexadecimal() {
    for three in ["&H3", "0x3", " 3"] {
        let (odd, plain) = (format!("{three},2,2"), "3,2,2");
        assert_same(bordered(&odd), bordered(plain), three);
    }
}

/// `ScaleX` and `ScaleY` are 100 only in a style that has no such field.
#[test]
fn an_empty_scale_is_zero() {
    for shape in [",100,0,0", "100,,0,0", " , ,0,0"] {
        assert!(is_blank(&render(shaped(shape), "gText")), "{shape}");
    }
}
