//! Painting a blurred-text tile: the cached, uncoloured layers
//! ([`BlurMasks`]) are coloured with the run's current colours and stacked
//! (shadow, border, fill), so a fade or colour change reuses the blurred masks.
//! The last painting is kept with the masks for frames whose colours stay put.

use std::sync::Arc;

use tiny_skia::Pixmap;

use crate::backends::coverage::composite;
use crate::pipeline::{TextData, TextEffect};

use super::blur_karaoke::karaoke_fill_layers;
use super::blur_layers::BlurMasks;

/// The colours a blurred tile is painted with.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct BlurColours {
    /// Straight RGBA fill colour.
    pub(super) fill: [u8; 4],
    pub(super) outline: Option<[u8; 4]>,
    pub(super) shadow: Option<[u8; 4]>,
    /// Karaoke `(progress, style, secondary colour)`.
    pub(super) karaoke: Option<(f32, u8, [u8; 4])>,
}

/// A run's blur, border, shadow and karaoke parameters, each from its first
/// effect of that kind.
#[derive(Clone, Copy)]
pub(super) struct BlurEffects {
    pub(super) radius: Option<f32>,
    pub(super) edge_blur: u32,
    pub(super) outline: Option<([u8; 4], f32, f32)>,
    pub(super) shadow: Option<([u8; 4], f32, f32)>,
    pub(super) karaoke: Option<(f32, u8, [u8; 4])>,
}

impl BlurEffects {
    pub(super) fn of(data: &TextData) -> Self {
        Self {
            radius: data.effects.iter().find_map(|e| match e {
                TextEffect::Blur { radius } => Some(*radius),
                _ => None,
            }),
            edge_blur: data
                .effects
                .iter()
                .find_map(|e| match e {
                    TextEffect::EdgeBlur { radius } => {
                        Some(crate::pipeline::edge_blur::passes(*radius))
                    }
                    _ => None,
                })
                .unwrap_or(0),
            outline: data.effects.iter().find_map(|e| match e {
                TextEffect::Outline {
                    color,
                    width_x,
                    width_y,
                } => Some((*color, *width_x, *width_y)),
                _ => None,
            }),
            shadow: data.effects.iter().find_map(|e| match e {
                TextEffect::Shadow {
                    color,
                    x_offset,
                    y_offset,
                } => Some((*color, *x_offset, *y_offset)),
                _ => None,
            }),
            karaoke: data.effects.iter().find_map(|e| match e {
                TextEffect::Karaoke {
                    progress,
                    style,
                    secondary,
                } => Some((*progress, *style, *secondary)),
                _ => None,
            }),
        }
    }

    /// The colours to paint the masks with, for a run whose fill is `fill`.
    pub(super) fn colours(&self, fill: [u8; 4]) -> BlurColours {
        BlurColours {
            fill,
            outline: self.outline.map(|(color, _, _)| color),
            shadow: self.shadow.map(|(color, _, _)| color),
            karaoke: self.karaoke,
        }
    }
}

/// A painted blurred tile: premultiplied RGBA, shared so a bitmap list can
/// hold it without a copy.
pub(super) struct PaintedTile {
    pub(super) data: Arc<Vec<u8>>,
    pub(super) width: u32,
    pub(super) height: u32,
}

/// The masks painted with `colours`, reusing the masks' last painting when
/// its colours are the same.
pub(super) fn painted(masks: &BlurMasks, colours: BlurColours) -> Option<Arc<PaintedTile>> {
    if let Some((last, tile)) = &*masks.painted.borrow() {
        if *last == colours {
            return Some(Arc::clone(tile));
        }
    }
    let pixmap = paint_blurred(masks, &colours)?;
    let tile = Arc::new(PaintedTile {
        width: pixmap.width(),
        height: pixmap.height(),
        data: Arc::new(pixmap.take()),
    });
    *masks.painted.borrow_mut() = Some((colours, Arc::clone(&tile)));
    Some(tile)
}

/// Colour and stack the masks (shadow, border, fill) into a premultiplied RGBA
/// tile. Karaoke colours the fill last, after any blur (see
/// [`karaoke_fill_layers`]).
fn paint_blurred(masks: &BlurMasks, colours: &BlurColours) -> Option<Pixmap> {
    let (width, height) = (masks.fill.width, masks.fill.height);
    let mut pixmap = Pixmap::new(width, height)?;
    let layered = [
        masks.shadow.clone().zip(colours.shadow),
        masks.outline.clone().zip(colours.outline),
    ];
    let fills = karaoke_fill_layers(
        masks.fill.clone(),
        colours.fill,
        colours.karaoke,
        masks.span,
    );
    for (tile, color) in layered.into_iter().flatten().chain(fills) {
        composite(pixmap.data_mut(), width, height, &tile, 0, 0, color);
    }
    Some(pixmap)
}
