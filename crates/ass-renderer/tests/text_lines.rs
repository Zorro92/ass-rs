//! Underline and strikeout are part of each glyph's outline, as in libass
//! (`ass_get_glyph_outline`): as wide as the glyph's advance, and drawn with
//! everything the glyph is drawn with.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const SIZE: usize = 480;

/// Render white text at 80 pixels without a border on a square frame.
fn render(text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nPlayResX: {SIZE}\nPlayResY: {SIZE}\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,80,&H00FFFFFF,&H000000FF,&H00FF0000,&H0000FF00,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(SIZE as u32, SIZE as u32);
    Renderer::new(BackendType::Software, context)
        .expect("renderer")
        .render_frame(&script, 100)
        .expect("render")
        .data()
        .to_vec()
}

/// Whether the pixel at `(x, y)` is white, or nearly so where the lines of two
/// letters meet, which are rounded one by one.
fn is_white(frame: &[u8], x: usize, y: usize) -> bool {
    frame[(y * SIZE + x) * 4..][..4].iter().all(|&c| c > 150)
}

/// The longest run of white pixels in a row, or in a column when `upright`,
/// and the row or column it is in.
fn longest_run(frame: &[u8], upright: bool) -> (usize, usize) {
    let white = |line: usize, i: usize| {
        let (x, y) = if upright { (line, i) } else { (i, line) };
        is_white(frame, x, y)
    };
    let run = |line: usize| {
        let mut longest = 0;
        let mut length = 0;
        for i in 0..SIZE {
            length = if white(line, i) { length + 1 } else { 0 };
            longest = longest.max(length);
        }
        (longest, line)
    };
    (0..SIZE).map(run).max().expect("rows")
}

const LINES: [&str; 2] = [r"\u1", r"\s1"];

#[test]
fn a_line_runs_under_the_spaces_too() {
    for line in LINES {
        let (length, _) = longest_run(&render(&format!("{{{line}}}l    l")), false);
        assert!(length > 80, "{line}: {length}");
    }
}

#[test]
fn letter_spacing_leaves_gaps_in_a_line() {
    for line in LINES {
        let run = |spacing| longest_run(&render(&format!("{{{line}{spacing}}}lll")), false).0;
        let (whole, spaced) = (run(""), run(r"\fsp30"));
        assert!(spaced.abs_diff(whole / 3) <= 2, "{line}: {whole} {spaced}");
    }
}

#[test]
fn a_line_is_stretched_and_turned_with_the_text() {
    for line in LINES {
        let plain = longest_run(&render(&format!("{{{line}}}l  l")), false).0;
        let wide = longest_run(&render(&format!("{{{line}\\fscx200}}l  l")), false).0;
        assert!(wide.abs_diff(plain * 2) <= 2, "{line}: {plain} {wide}");
        let turned = longest_run(&render(&format!("{{{line}\\frz90}}l  l")), true).0;
        assert!(turned.abs_diff(plain) <= 2, "{line}: {plain} {turned}");
    }
}

#[test]
fn a_line_has_the_border_and_the_shadow_of_the_text() {
    for (line, blur) in [(r"\u1", ""), (r"\s1", ""), (r"\u1", r"\blur0.5")] {
        let text = format!(r"{{{line}{blur}\bord5\yshad20}}l     l");
        let frame = render(&text);
        let (_, row) = longest_run(&frame, false);
        let colour_below = |channel: usize| {
            (row..row + 30)
                .filter(|y| {
                    let pixel = &frame[(y * SIZE + SIZE / 2) * 4..][..4];
                    pixel[channel] > 200 && pixel[(channel + 1) % 3] < 40
                })
                .count()
        };
        assert!(colour_below(2) >= 4, "{text}: border");
        assert!(colour_below(1) >= 4, "{text}: shadow");
    }
}

/// The most that alpha changes when letters move by an eighth of a pixel each
/// way, which they do when a line under them changes where their middle is.
const EIGHTH: u8 = 66;

#[test]
fn a_line_does_not_cut_the_letters_it_crosses() {
    for line in LINES {
        let plain = render("gjpqy");
        let lined = render(&format!("{{{line}}}gjpqy"));
        assert!(lined != plain, "{line}");
        let mut alphas = plain.chunks_exact(4).zip(lined.chunks_exact(4));
        assert!(
            alphas.all(|(a, b)| b[3].saturating_add(EIGHTH) >= a[3]),
            "{line}"
        );
    }
}
