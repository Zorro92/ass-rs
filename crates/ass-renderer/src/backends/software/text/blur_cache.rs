//! Cache of blurred-text masks ([`BlurMasks`]), keyed by everything that
//! shapes them and nothing that only colours them. A fading, colour-animated
//! or karaoke run is rasterized and blurred once and only repainted per frame,
//! as libass caches its blurred bitmaps apart from their colours.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use tiny_skia::Transform;

use crate::pipeline::{shaping::TextLines, TextData, TextEffect};

use super::super::cache::transform_key;
use super::blur_layers::BlurMasks;
use super::blur_paint::{painted, BlurEffects, PaintedTile};

/// Masks kept before the cache is dropped wholesale, to bound its memory.
const MAX_ENTRIES: usize = 512;

/// Everything a run's [`BlurMasks`] depend on: the glyphs, their local
/// transform, the blur, the border and shadow geometry, and whether the fill
/// is cut out of the border and shadow. Colours, alpha and karaoke progress are
/// left out; they are applied when the masks are painted.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct BlurMaskKey {
    /// The font set that `font` is a family of.
    fonts: u64,
    text: String,
    font: String,
    size: u32,
    spacing: u32,
    kerning: bool,
    bold: bool,
    italic: bool,
    lines: TextLines,
    blur: u32,
    edge_blur: u32,
    outline: Option<(u32, u32)>,
    shadow: Option<(u32, u32)>,
    under_fill: (bool, bool),
    transform: [u32; 6],
    /// The outline of a `\p` drawing, which replaces the shaped text.
    drawing: Option<Arc<[u32]>>,
}

impl BlurMaskKey {
    pub(super) fn new(
        fonts: u64,
        data: &TextData,
        (bold, italic): (bool, bool),
        effects: &BlurEffects,
        local: Transform,
    ) -> Self {
        Self {
            fonts,
            text: data.text.clone(),
            font: data.font_family.clone(),
            size: data.font_size.to_bits(),
            spacing: data.spacing.to_bits(),
            kerning: data.kerning,
            bold,
            italic,
            lines: data.lines(),
            blur: effects.radius.unwrap_or(0.0).to_bits(),
            edge_blur: effects.edge_blur,
            outline: effects
                .outline
                .map(|(_, wx, wy)| (wx.to_bits(), wy.to_bits())),
            shadow: effects.shadow.map(|(_, x, y)| (x.to_bits(), y.to_bits())),
            under_fill: (data.border_under_fill, data.shadow_under_fill),
            transform: transform_key(local),
            drawing: data.drawing.as_ref().map(|shape| Arc::clone(&shape.key)),
        }
    }
}

std::thread_local! {
    static BLUR_MASKS: RefCell<HashMap<BlurMaskKey, Rc<BlurMasks>>> =
        RefCell::new(HashMap::new());
}

/// The cached masks for `key`, if any.
pub(super) fn cached_masks(key: &BlurMaskKey) -> Option<Rc<BlurMasks>> {
    BLUR_MASKS.with(|cache| cache.borrow().get(key).cloned())
}

/// Keep `masks` for `key`, dropping the whole cache first when it is full.
pub(super) fn store_masks(key: BlurMaskKey, masks: Rc<BlurMasks>) {
    BLUR_MASKS.with(|cache| {
        let mut map = cache.borrow_mut();
        if map.len() >= MAX_ENTRIES {
            map.clear();
        }
        map.insert(key, masks);
    });
}

/// Whether a blurred run draws nothing besides its blurred tile, so a cache
/// hit can stand for the whole layer. A clip cuts the tile.
fn tile_is_whole_layer(data: &TextData) -> bool {
    data.effects.iter().all(|e| {
        matches!(
            e,
            TextEffect::Blur { .. }
                | TextEffect::EdgeBlur { .. }
                | TextEffect::Outline { .. }
                | TextEffect::Shadow { .. }
                | TextEffect::Bold
                | TextEffect::Italic
                | TextEffect::Underline
                | TextEffect::Strikethrough
                | TextEffect::Rotation { .. }
                | TextEffect::Scale { .. }
                | TextEffect::Shear { .. }
                | TextEffect::Karaoke { .. }
        )
    })
}

impl super::super::SoftwareBackend {
    /// Draw a blurred text layer from its cached masks, skipping the font
    /// lookup and the glyph paths. Returns `true` on a hit. Only for `\blur`
    /// runs without `\frx`/`\fry` (checked by the caller) whose tile is the
    /// whole layer.
    pub(in crate::backends::software) fn blur_mask_hit(
        &mut self,
        data: &TextData,
        style: (bool, bool),
        base_transform: Transform,
        baseline_y: f32,
    ) -> bool {
        let effects = BlurEffects::of(data);
        if effects.radius.is_none() || !tile_is_whole_layer(data) {
            return false;
        }
        let local = base_transform.post_translate(-data.x, -baseline_y);
        let key = BlurMaskKey::new(self.fonts.id(), data, style, &effects, local);
        let Some(masks) = cached_masks(&key) else {
            return false;
        };
        let Some(tile) = painted(&masks, effects.colours(data.color)) else {
            return true;
        };
        let x = data.x + masks.offset.0 as f32;
        let y = baseline_y + masks.offset.1 as f32;
        let emitted = super::super::cache::EMIT_SINK.with(|sink| {
            let mut sink = sink.borrow_mut();
            let Some(list) = sink.as_mut() else {
                return false;
            };
            list.push(crate::backends::coverage::RenderBitmap::Rgba {
                width: tile.width,
                height: tile.height,
                pixels: Arc::clone(&tile.data),
                x: x.round() as i32,
                y: y.round() as i32,
            });
            true
        });
        if !emitted {
            self.draw_blurred_tile(&tile, (x, y), None);
        }
        true
    }

    /// SourceOver-blend a painted blurred tile into the frame at `origin`,
    /// clipped by the frame-sized `clip` mask (which covers the shadow and
    /// border too, as in libass).
    pub(super) fn draw_blurred_tile(
        &mut self,
        tile: &PaintedTile,
        (x, y): (f32, f32),
        clip: Option<&tiny_skia::Mask>,
    ) {
        let Some(pixmap) =
            tiny_skia::PixmapRef::from_bytes(tile.data.as_slice(), tile.width, tile.height)
        else {
            return;
        };
        let paint = tiny_skia::PixmapPaint {
            blend_mode: tiny_skia::BlendMode::SourceOver,
            ..Default::default()
        };
        self.pixmap
            .draw_pixmap(0, 0, pixmap, &paint, Transform::from_translate(x, y), clip);
    }
}
