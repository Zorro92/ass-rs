//! `\alpha` sets the alpha of all four colours, as libass does: the fill,
//! border and shadow all follow it, a later `\1a`-`\4a` overrides it (and a
//! later `\alpha` overrides those), and `\t` animates each alpha from its own
//! current value.

#![cfg(feature = "software-backend")]

use ass_core::parser::Script;
use ass_renderer::backends::coverage::RenderBitmap;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const FILL: [u8; 3] = [255, 255, 255];
const BORDER: [u8; 3] = [255, 0, 0];
const SHADOW: [u8; 3] = [0, 0, 255];

fn script(override_tags: &str) -> String {
    format!(
        "[Script Info]
ScriptType: v4.00+
PlayResX: 640
PlayResY: 360

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Arial,64,&H00FFFFFF,&H000000FF,&H000000FF,&H00FF0000,1,0,0,0,100,100,0,0,1,3,2,5,10,10,10,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{override_tags}}}HIM
"
    )
}

/// Alpha (255 opaque) of the fill, border and shadow at `time_cs`; a layer
/// that is not drawn counts as transparent.
fn alphas(override_tags: &str, time_cs: u32) -> [u8; 3] {
    let text = script(override_tags);
    let script = Script::parse(&text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(640, 360)).expect("renderer");
    let colors: Vec<[u8; 4]> = renderer
        .render_frame_bitmaps(&script, time_cs)
        .expect("bitmaps")
        .into_iter()
        .map(|bitmap| match bitmap {
            RenderBitmap::Coverage { color, .. } => color,
            RenderBitmap::Rgba { .. } => panic!("expected coverage bitmaps"),
        })
        .collect();
    [FILL, BORDER, SHADOW].map(|rgb| {
        colors
            .iter()
            .find(|color| color[..3] == rgb)
            .map_or(0, |color| color[3])
    })
}

#[test]
fn alpha_applies_to_fill_border_and_shadow() {
    assert_eq!(alphas("", 500), [255, 255, 255]);
    assert_eq!(alphas(r"\alpha&H80&", 500), [127, 127, 127]);
    assert_eq!(alphas(r"\alpha&HFF&", 500), [0, 0, 0]);
}

#[test]
fn the_later_alpha_tag_wins() {
    assert_eq!(alphas(r"\3a&H00&\alpha&HFF&", 500), [0, 0, 0]);
    assert_eq!(alphas(r"\alpha&HFF&\3a&H00&", 500), [0, 255, 0]);
    assert_eq!(alphas(r"\alpha&HFF&\1a&H00&", 500), [255, 0, 0]);
}

#[test]
fn transforms_animate_each_colour_alpha() {
    assert_eq!(alphas(r"\t(0,1,\3a&HFF&\4a&H80&)", 500), [255, 0, 127]);
    assert_eq!(alphas(r"\t(0,1000,\1a&HFF&)", 50), [128, 255, 255]);
}

#[test]
fn transformed_alpha_starts_from_each_current_alpha() {
    assert_eq!(alphas(r"\t(0,1000,\alpha&HFF&)", 50), [128, 128, 128]);
    assert_eq!(
        alphas(r"\3a&HFF&\t(0,1000,\alpha&H00&)", 50),
        [255, 128, 255]
    );
}

#[test]
fn event_tags_read_alpha_into_every_colour() {
    use ass_renderer::pipeline::tag_processor::process_event_tags;
    let (tags, _) = process_event_tags(r"{\1a&HFF&\alpha&H80&}x", None).expect("tags");
    let colors = tags.colors;
    let alphas = [colors.alpha1, colors.alpha2, colors.alpha3, colors.alpha4];
    assert_eq!(alphas, [Some(127); 4]);
}

#[test]
fn transforms_read_colour_alphas_and_colours() {
    use ass_renderer::pipeline::transform::{AnimatableTag, TransformAnimation};
    let animation = TransformAnimation::parse(r"(\2a&H80&\4c&HFF0000&)").expect("transform");
    assert!(matches!(
        animation.target_tags.as_slice(),
        [
            AnimatableTag::SecondaryAlpha(0x80),
            AnimatableTag::ShadowColor([0, 0, 255, _])
        ]
    ));
}

#[test]
fn alpha_values_keep_their_low_byte() {
    assert_eq!(alphas(r"\1a&H1FF&", 0)[0], 0);
    assert_eq!(alphas(r"\1a&H180&", 0)[0], 127);
}

#[test]
fn animated_alpha_wraps_past_ff() {
    assert_eq!(alphas(r"\1a0\t(\1a1FF)", 400)[0], 51);
    assert_eq!(alphas(r"\1a0\t(\1a1FF)", 510)[0], 251);
}
