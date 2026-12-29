//! The border and shadow keep the area under the fill only while libass would:
//! a translucent or fading fill has its coverage cut out of the border (so the
//! border does not show through it), and a fully transparent fill casts no
//! shadow without a border.

#![cfg(feature = "software-backend")]

use std::collections::HashMap;
use std::sync::Arc;

use ass_core::parser::Script;
use ass_renderer::backends::coverage::RenderBitmap;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

const W: u32 = 640;
const H: u32 = 360;

fn script(override_tags: &str, outline: u32, shadow: u32) -> String {
    format!(
        "[Script Info]
ScriptType: v4.00+
PlayResX: 640
PlayResY: 360

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,1,0,0,0,100,100,0,0,1,{outline},{shadow},5,10,10,10,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{{{override_tags}}}HIM
"
    )
}

struct Mask {
    x: i32,
    y: i32,
    width: u32,
    coverage: Arc<Vec<u8>>,
    color: [u8; 4],
}

impl Mask {
    fn pixels(&self) -> impl Iterator<Item = ((i32, i32), u8)> + '_ {
        self.coverage.iter().enumerate().map(|(i, &c)| {
            let i = u32::try_from(i).expect("index");
            (
                (
                    self.x + i32::try_from(i % self.width).expect("x"),
                    self.y + i32::try_from(i / self.width).expect("y"),
                ),
                c,
            )
        })
    }
}

fn masks(text: &str, time_cs: u32) -> Vec<Mask> {
    let script = Script::parse(text).expect("parse");
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(W, H)).expect("renderer");
    renderer
        .render_frame_bitmaps(&script, time_cs)
        .expect("bitmaps")
        .into_iter()
        .map(|bitmap| match bitmap {
            RenderBitmap::Coverage {
                width,
                coverage,
                x,
                y,
                color,
                ..
            } => Mask {
                x,
                y,
                width,
                coverage,
                color,
            },
            RenderBitmap::Rgba { .. } => panic!("expected coverage bitmaps"),
        })
        .collect()
}

/// Border coverage at every pixel the fill covers completely.
fn border_under_solid_fill(text: &str, time_cs: u32) -> Vec<u8> {
    let layers = masks(text, time_cs);
    let [border, fill] = layers.as_slice() else {
        panic!("expected border and fill, got {} bitmaps", layers.len());
    };
    let border: HashMap<(i32, i32), u8> = border.pixels().collect();
    let under: Vec<u8> = fill
        .pixels()
        .filter(|&(_, c)| c == 255)
        .map(|(p, _)| border.get(&p).copied().unwrap_or(0))
        .collect();
    assert!(!under.is_empty(), "fill has no solid pixels");
    under
}

#[test]
fn opaque_fill_keeps_border_under_it() {
    let under = border_under_solid_fill(&script(r"\fad(1000,1000)", 3, 0), 500);
    assert!(under.iter().all(|&c| c == 255));
}

#[test]
fn fading_fill_cuts_border_under_it() {
    let under = border_under_solid_fill(&script(r"\fad(1000,1000)", 3, 0), 20);
    assert!(under.iter().all(|&c| c == 0));
}

#[test]
fn translucent_fill_cuts_border_under_it() {
    for tags in ["", r"\blur1", r"\be1", r"\frx30", r"\fry-20\blur1"] {
        let translucent = script(&format!(r"\1a&H80&{tags}"), 3, 0);
        let under = border_under_solid_fill(&translucent, 500);
        assert!(under.iter().all(|&c| c == 0), "{tags}");
    }
}

#[test]
fn transparent_fill_without_border_casts_no_shadow() {
    assert_eq!(masks(&script("", 0, 2), 500).len(), 2);
    assert_eq!(masks(&script(r"\1a&HFF&", 0, 2), 500).len(), 1);
}

#[test]
fn transparent_fill_keeps_shadow_for_fill_karaoke() {
    let has_shadow = |tags: &str| {
        masks(&script(tags, 0, 2), 500)
            .iter()
            .any(|m| m.color == [0, 0, 0, 255])
    };
    assert!(has_shadow(r"\1a&HFF&\kf1000"));
    assert!(!has_shadow(r"\1a&HFF&\k1000"));
}
