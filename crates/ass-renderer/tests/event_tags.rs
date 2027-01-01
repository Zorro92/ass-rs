//! `\pos`, `\move`, `\org` and `\an`/`\a` belong to the whole event, as in
//! libass: they apply to the text before them too, and only the first one
//! counts. The first `\fad`/`\fade` counts too, for the text after it.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render `text` in an event of ten seconds at half a second.
fn render(text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,60,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,3,2,3,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(640, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 50).expect("render");
    frame.data().to_vec()
}

/// Require `text` to look like `meaning`, and not like the bare text. Both
/// must split into the same runs.
fn assert_same(text: &str, meaning: &str) {
    let want = render(meaning);
    assert!(want != render(r"{\b0}Wo{\b1}rds"), "{meaning} does nothing");
    assert!(render(text) == want, "{text} is not {meaning}");
}

const PLACES: [&str; 5] = [
    r"\pos(300,100)",
    r"\move(300,100,500,200,0,1000)",
    r"\an5",
    r"\a10",
    r"\frz20\org(500,100)",
];

#[test]
fn a_tag_after_the_text_places_all_of_it() {
    for place in PLACES {
        let turn = if place.contains("frz") { r"\frz20" } else { "" };
        let place = place.trim_start_matches(turn);
        let first = format!(r"{{\b0{turn}{place}}}Wo{{\b1}}rds");
        assert_same(&format!(r"{{\b0{turn}}}Wo{{\b1{place}}}rds"), &first);
        assert_same(&format!(r"{{\b0{turn}}}Wo{{\b1}}rds{{{place}}}"), &first);
    }
}

#[test]
fn the_first_place_counts() {
    let pos = r"{\b0\pos(300,100)}Wo{\b1}rds";
    assert_same(r"{\b0\pos(300,100)\pos(400,200)}Wo{\b1}rds", pos);
    assert_same(r"{\b0\pos(300,100)}Wo{\b1\move(9,9,99,99)}rds", pos);
    let moving = r"{\b0\move(300,100,500,200)}Wo{\b1}rds";
    assert_same(r"{\b0\move(300,100,500,200)}Wo{\b1\pos(9,9)}rds", moving);
    let second = r"{\b0\move(300,100,500,200)}Wo{\b1\move(9,9,99,99)}rds";
    assert_same(second, moving);
    assert_same(r"{\b0\pos(5)\pos(300,100)}Wo{\b1}rds", pos);
}

/// `\r` does not make room for another one.
#[test]
fn the_first_alignment_counts() {
    assert_same(r"{\b0\an5\an7}Wo{\b1}rds", r"{\b0\an5}Wo{\b1}rds");
    assert_same(r"{\b0\an5}Wo{\r\b1\a6}rds", r"{\b0\an5}Wo{\b1}rds");
    assert_same(r"{\b0\a6\an1}Wo{\b1}rds", r"{\b0\an8}Wo{\b1}rds");
}

/// An alignment that does not exist stands for the style's, and is the first
/// one all the same.
#[test]
fn an_invalid_first_alignment_keeps_the_style_alignment() {
    let plain = render(r"{\b0}Wo{\b1}rds");
    for tag in [r"\an0", r"\an", r"\a12", r"\an10"] {
        let text = format!(r"{{\b0{tag}\an7}}Wo{{\b1\a6}}rds");
        assert!(render(&text) == plain, "{text}");
    }
}

#[test]
fn the_first_fade_counts_for_the_text_after_it() {
    assert_same(
        r"{\b0\fad(1000,0)\fad(100,0)}Wo{\b1}rds",
        r"{\b0\fad(1000,0)}Wo{\b1}rds",
    );
    let late = r"{\b0}Wo{\b1\fad(1000,0)}rds";
    assert_same(r"{\b0}Wo{\b1\fad(1000,0)\fad(100,0)}rds", late);
    assert!(render(late) != render(r"{\b0\fad(1000,0)}Wo{\b1}rds"));
}

/// A fade that starts no run of its own has no effect on the rest of its line,
/// but it has on the lines after it.
#[test]
fn a_fade_inside_a_run_starts_with_the_next_line() {
    assert!(render(r"Wo{\fad(1000,0)}rds") == render("Words"));
    for (text, runs) in [
        (r"Wo\N{FADE}rds", r"Wo\N{OTHER}rds"),
        (r"Wo\N {FADE}rds", r"Wo\N {OTHER}rds"),
        (r"Wo{FADE}rd\N s", r"Word\N{OTHER}s"),
        (r"Wo\Nr{FADE}ds", r"Wo\Nrds"),
        (
            r"{\q1}Words words words {FADE}words",
            r"{\q1}Words words words {OTHER}words",
        ),
        (
            r"{\q1}Wo{FADE}rds words words words",
            r"{\q1}Words words words {OTHER}words",
        ),
    ] {
        let text = text.replace("FADE", r"\fad(1000,0)");
        let runs = runs.replace("OTHER", r"\2c&H1&\fad(1000,0)");
        assert!(render(&text) == render(&runs), "{text} is not {runs}");
    }
}
