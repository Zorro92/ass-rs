//! What is kept between frames takes no more memory than the caller allows,
//! and the frames don't depend on it.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::coverage::RenderBitmap;
use ass_renderer::cache::CacheLimits;
use ass_renderer::{BackendType, RenderContext, Renderer};
use std::sync::Arc;

const HEADER: &str = "[Script Info]\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,64,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,2,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";

/// Every kind of mask in new shapes in every frame: a growing text, a turning
/// drawing and a clip.
const EVENTS: &str = r"Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{\blur3\t(\fscx300\fscy300)}Growing
Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{\an7\pos(0,0)\clip(m 0 0 l 600 0 300 300)\t(\frz90)}Clipped
Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{\an7\pos(0,0)\bord0\shad0\blur2\p1\t(\fscx300)}m 0 0 l 200 0 200 200 0 200
";

fn renderer(limits: Option<CacheLimits>) -> Renderer {
    let mut renderer =
        Renderer::new(BackendType::Software, RenderContext::new(320, 180)).expect("renderer");
    if let Some(limits) = limits {
        renderer.set_cache_limits(limits);
    }
    renderer
}

fn draw(renderer: &mut Renderer, time: u32) -> Vec<u8> {
    let source = [HEADER, EVENTS].concat();
    let script = Script::parse(&source).expect("parse");
    let frame = renderer.render_frame(&script, time).expect("frame");
    frame.data().to_vec()
}

/// The limits are checked between frames, so one frame can add to them.
#[test]
fn masks_stay_within_their_limit() {
    let masks = 1 << 19;
    let limits = CacheLimits {
        masks,
        ..CacheLimits::default()
    };
    let (mut limited, mut free) = (renderer(Some(limits)), renderer(None));
    for time in (0..1000).step_by(50) {
        assert!(
            draw(&mut limited, time) == draw(&mut free, time),
            "the frames at {time} differ"
        );
        let taken = limited.cache_usage().masks;
        assert!(0 < taken && taken < 2 * masks, "{taken} bytes at {time}");
    }
    let taken = free.cache_usage().masks;
    assert!(taken > 3 * masks, "{taken} bytes without a limit");
}

/// What the last frame used is kept for the next one, whatever the limit is.
#[test]
fn the_masks_of_the_last_frame_are_kept() {
    let mut renderer = renderer(Some(CacheLimits { masks: 0, fonts: 0 }));
    let mut usage = [500; 5].map(|time| {
        draw(&mut renderer, time);
        renderer.cache_usage().masks
    });
    usage.reverse();
    assert!(usage[0] > 0 && usage[0] == usage[1], "{usage:?}");
}

/// The colours of the text change in every frame, its masks don't.
#[test]
fn masks_that_are_used_again_take_no_more_memory() {
    let event = r"Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{\fad(9000,0)}Text";
    let source = [HEADER, event].concat();
    let script = Script::parse(&source).expect("parse");
    let mut renderer = renderer(None);
    let usage = [100, 200, 300].map(|time| {
        renderer.render_frame(&script, time).expect("frame");
        renderer.cache_usage().masks
    });
    assert!(usage[0] > 0 && usage[1..] == [usage[1]; 2], "{usage:?}");
    assert!(usage[1] <= usage[0], "{usage:?}");
}

#[test]
fn a_new_limit_counts_at_once() {
    let mut renderer = renderer(None);
    assert_eq!(renderer.cache_usage().total(), 0);
    let before = draw(&mut renderer, 500);
    let usage = renderer.cache_usage();
    assert!(usage.masks > 0 && usage.fonts > 0, "{usage:?}");
    renderer.set_cache_limits(CacheLimits { masks: 0, fonts: 0 });
    assert_eq!(renderer.cache_usage().total(), 0);
    assert!(draw(&mut renderer, 500) == before);
}

/// Every frame of the fade needs the same masks, more than a cache may keep.
#[test]
fn masks_beyond_the_limits_are_not_made_again() {
    let event = r"Dialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{\an7\pos(0,0)\fad(9000,0)\p1}m 0 0 l 640 0 640 360 0 360";
    let source = [HEADER, event].concat();
    let script = Script::parse(&source).expect("parse");
    let context = RenderContext::new(6400, 6400);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    renderer.set_cache_limits(CacheLimits {
        masks: 1000,
        fonts: 1000,
    });
    let masks = [100, 200, 300].map(|time| {
        let bitmaps = renderer.render_frame_bitmaps(&script, time);
        let bitmaps = bitmaps.expect("bitmaps").into_iter();
        bitmaps.map(mask).collect::<Vec<_>>()
    });
    assert!(renderer.cache_usage().masks > 72 << 20);
    for others in &masks[1..] {
        let is_same = |(a, b): (&Arc<Vec<u8>>, &Arc<Vec<u8>>)| Arc::ptr_eq(a, b);
        assert!(!others.is_empty() && others.iter().zip(&masks[0]).all(is_same));
    }
}

fn mask(bitmap: RenderBitmap) -> Arc<Vec<u8>> {
    match bitmap {
        RenderBitmap::Coverage { coverage, .. } => coverage,
        RenderBitmap::Rgba { pixels, .. } => pixels,
    }
}
