//! Positioned-bitmap emit / blend of cached coverage tiles for the software
//! text layer.

#[cfg(feature = "nostd")]
use alloc::{vec, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

/// Emit a layer's cached coverage as positioned [`RenderBitmap`]s (shadow, then
/// outline, then fill), applying the current colours at the rounded screen
/// anchor. Producing each is an `Arc` clone of the cached tile, so a
/// geometry-static layer costs almost nothing — this is the libass-style output.
#[cfg(not(feature = "nostd"))]
fn emit_cached(
    cached: &super::CachedCoverage,
    anchor: (i32, i32),
    colors: super::super::LayerColors,
    under_fill: super::super::UnderFill,
    karaoke_sweep: Option<(f32, [u8; 4])>,
) -> Vec<crate::backends::coverage::RenderBitmap> {
    use crate::backends::coverage::RenderBitmap;
    let (anchor_x, anchor_y) = anchor;
    let (outline_color, shadow, fill_color) = colors;
    let mut out = Vec::new();
    let bitmap =
        |tile: &crate::backends::coverage::CoverageTile, x: i32, y: i32, color: [u8; 4]| {
            RenderBitmap::Coverage {
                width: tile.width,
                height: tile.height,
                coverage: tile.data.clone(),
                x,
                y,
                color,
            }
        };
    let (border_under_fill, shadow_under_fill) = under_fill;
    // Shadow: the bordered glyph (or the bare fill without a border) in the
    // shadow colour, displaced. A fully transparent fill is cut out of it, and
    // without a border such a run casts no shadow, as in libass.
    let shadow_tile = if cached.outline.is_some() {
        cached.outline_tile(shadow_under_fill)
    } else if shadow_under_fill {
        cached.fill.as_ref()
    } else {
        None
    };
    if let (Some((color, (dx, dy))), Some((tile, ox, oy))) = (shadow, shadow_tile) {
        out.push(bitmap(tile, anchor_x + ox + dx, anchor_y + oy + dy, color));
    }
    if let (Some(color), Some((tile, ox, oy))) =
        (outline_color, cached.outline_tile(border_under_fill))
    {
        out.push(bitmap(tile, anchor_x + ox, anchor_y + oy, color));
    }
    if let Some((tile, ox, oy)) = &cached.fill {
        let (x, y) = (anchor_x + ox, anchor_y + oy);
        match karaoke_sweep {
            // Swept `\K`/`\kf`: not-yet-sung syllables are wholly secondary,
            // fully-sung wholly primary (both reuse the shared tile, no copy);
            // only the one syllable mid-sweep needs a secondary base plus a
            // primary fill cropped to the advancing boundary.
            Some((progress, secondary)) if progress <= 0.0 => {
                out.push(bitmap(tile, x, y, secondary));
            }
            Some((progress, _)) if progress >= 1.0 => {
                out.push(bitmap(tile, x, y, fill_color));
            }
            Some((progress, secondary)) => {
                out.push(bitmap(tile, x, y, secondary));
                let cols = (1.0 + progress * (tile.width as f32 - 2.0))
                    .round()
                    .clamp(0.0, tile.width as f32) as u32;
                if cols > 0 {
                    out.push(RenderBitmap::Coverage {
                        width: cols,
                        height: tile.height,
                        coverage: crop_coverage_columns(tile, cols),
                        x,
                        y,
                        color: fill_color,
                    });
                }
            }
            None => out.push(bitmap(tile, x, y, fill_color)),
        }
    }
    out
}

/// Copy the leftmost `cols` columns of a coverage tile into a new buffer — the
/// "sung" portion of a swept karaoke syllable.
#[cfg(not(feature = "nostd"))]
fn crop_coverage_columns(
    tile: &crate::backends::coverage::CoverageTile,
    cols: u32,
) -> std::sync::Arc<Vec<u8>> {
    let cols = cols.min(tile.width) as usize;
    let width = tile.width as usize;
    let mut data = vec![0u8; cols * tile.height as usize];
    for y in 0..tile.height as usize {
        let src = y * width;
        let dst = y * cols;
        data[dst..dst + cols].copy_from_slice(&tile.data[src..src + cols]);
    }
    std::sync::Arc::new(data)
}

/// Composite cached coverage tiles (shadow, then outline, then fill) onto the
/// premultiplied `frame`-sized buffer at the run's rounded screen anchor:
/// emits the layer's bitmaps in the current colours, cuts them to the layer's
/// clips like libass, and blends them in order. As in
/// libass, the shadow's offset is on the screen, not turned with the text.
#[cfg(not(feature = "nostd"))]
pub(super) fn composite_cached(
    dst: &mut [u8],
    (pixmap_w, pixmap_h): (u32, u32),
    cached: &super::CachedCoverage,
    run: &super::run_key::CoverageRun,
    data: &crate::pipeline::TextData,
    baseline_y: f32,
) {
    use super::super::clip_masks::clip_mask;
    use crate::backends::coverage::{clip::clip_bitmap, composite_bitmap};
    let shadow = run
        .shadow
        .map(|(color, sx, sy)| (color, (sx.round() as i32, sy.round() as i32)));
    let mut bitmaps = emit_cached(
        cached,
        (data.x.round() as i32, baseline_y.round() as i32),
        (
            run.outline.map(|(color, _, _)| color),
            shadow,
            run.fill_color,
        ),
        (data.border_under_fill, data.shadow_under_fill),
        run.karaoke_sweep,
    );
    if let Some(clip) = run.clip {
        bitmaps = bitmaps
            .into_iter()
            .flat_map(|bitmap| clip_bitmap(bitmap, &clip, (pixmap_w, pixmap_h)))
            .collect();
    }
    if let Some(shape) = &run.clip_shape {
        let mask = clip_mask(shape, (pixmap_w, pixmap_h));
        bitmaps = bitmaps
            .into_iter()
            .filter_map(|bitmap| mask.clip_bitmap(bitmap, shape.inverse))
            .collect();
    }
    super::EMIT_SINK.with(|sink| {
        let mut sink = sink.borrow_mut();
        if let Some(sink) = sink.as_mut() {
            // Collecting the bitmap list: hand the layer's bitmaps over instead of
            // blending them into a frame buffer.
            sink.extend(bitmaps);
        } else {
            for bitmap in &bitmaps {
                composite_bitmap(dst, pixmap_w, pixmap_h, bitmap);
            }
        }
    });
}
