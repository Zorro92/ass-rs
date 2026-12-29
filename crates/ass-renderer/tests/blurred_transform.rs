//! Blurred text (`\blur`, `\be`) is scaled, rotated and sheared like sharp
//! text: its glyphs land where the sharp ones do, softened, as in libass.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: u32 = 640;
const H: u32 = 360;

fn script(tags: &str) -> String {
    format!(
        "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,0,0,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{\\pos(320,180){tags}}}HIM\n"
    )
}

fn render(renderer: &mut Renderer, tags: &str) -> Vec<u8> {
    let text = script(tags);
    let script = Script::parse(&text).expect("parse");
    renderer
        .render_frame(&script, 500)
        .expect("render")
        .data()
        .to_vec()
}

fn renderer() -> Renderer {
    Renderer::new(BackendType::Software, RenderContext::new(W, H)).expect("renderer")
}

/// `(left, top, right, bottom)` of the pixels at least half covered.
fn ink_box(frame: &[u8]) -> (usize, usize, usize, usize) {
    frame
        .chunks_exact(4)
        .enumerate()
        .filter(|(_, px)| px[3] >= 128)
        .map(|(i, _)| (i % W as usize, i / W as usize))
        .fold((usize::MAX, usize::MAX, 0, 0), |(l, t, r, b), (x, y)| {
            (l.min(x), t.min(y), r.max(x), b.max(y))
        })
}

/// Assert that the blurred box matches the sharp one within `slack` pixels.
fn assert_same_place(
    tags: &str,
    sharp: (usize, usize, usize, usize),
    blurred: (usize, usize, usize, usize),
) {
    let slack = 4;
    let pairs = [
        (sharp.0, blurred.0),
        (sharp.1, blurred.1),
        (sharp.2, blurred.2),
        (sharp.3, blurred.3),
    ];
    assert!(
        pairs.iter().all(|&(s, b)| s.abs_diff(b) <= slack),
        "{tags}: sharp {sharp:?}, blurred {blurred:?}"
    );
}

#[test]
fn blurred_text_follows_scale_rotation_and_shear() {
    for tags in [
        r"\fscx160",
        r"\frz40",
        r"\fax0.4",
        r"\fscx50\frz-30",
        r"\frx40",
        r"\fry50\frz10",
    ] {
        for blur in [r"\blur2", r"\be2"] {
            let sharp = ink_box(&render(&mut renderer(), tags));
            let blurred = ink_box(&render(&mut renderer(), &format!("{tags}{blur}")));
            assert_same_place(&format!("{tags}{blur}"), sharp, blurred);
        }
    }
}

#[test]
fn a_cached_blurred_tile_is_not_reused_for_another_transform() {
    let mut renderer = renderer();
    let plain = ink_box(&render(&mut renderer, r"\blur2"));
    let rotated = ink_box(&render(&mut renderer, r"\blur2\frz40"));
    let sharp = ink_box(&render(&mut self::renderer(), r"\frz40"));
    assert_ne!(plain, rotated, "rotation ignored");
    assert_same_place(r"\frz40 after \blur2", sharp, rotated);
}

/// libass shifts the shadow bitmap in screen space after the glyphs are
/// transformed, so `\xshad` moves it right even on rotated text. The shadow
/// also moves the centre 20 px left, which `\org` makes up for.
#[test]
fn blurred_shadow_offset_is_not_rotated() {
    let tags = r"\blur1\frz90\shad0\xshad20\org(340,180)";
    let (left, top, right, bottom) = ink_box(&render(&mut renderer(), r"\frz90"));
    let blurred = ink_box(&render(&mut renderer(), tags));
    assert_same_place(tags, (left, top, right + 20, bottom), blurred);
}
