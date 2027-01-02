//! Rasterized `\clip`/`\iclip` drawings, kept between layers and frames as
//! libass keeps them in its bitmap cache. Like the ones of glyphs, their edges
//! are at whole steps from their middle.

use std::sync::Arc;

use crate::backends::coverage::clip::ShapeMask;
use crate::backends::raster::Rasterizer;
use crate::pipeline::drawing::ClipShape;
use crate::pipeline::outline::UNITS;
use crate::utils::LimitedCache;

use super::glyph_map::GlyphMap;
use super::glyph_mask::{GlyphShape, Outlines};
use super::matrix::Matrix;
use super::step_map::StepMap;

/// The memory that the masks may take: one can be as large as the frame.
const MAX_BYTES: usize = 64 << 20;

/// An outline's number, the steps to its edges and to its middle, and the size
/// of the frame it is rasterized for.
type MaskKey = (u64, StepMap, (i32, i32), (u32, u32));

/// The masks that clipped last.
pub(super) struct ClipMasks(LimitedCache<MaskKey, Arc<ShapeMask>>);

impl Default for ClipMasks {
    fn default() -> Self {
        Self(LimitedCache::new(MAX_BYTES))
    }
}

impl ClipMasks {
    /// The bytes that the masks take.
    pub(super) const fn kept_bytes(&self) -> usize {
        self.0.kept_bytes()
    }

    /// Drop masks if they take more than their limit, as is due between frames.
    pub(super) fn trim(&mut self) {
        self.0.trim();
    }

    /// Drop the masks used longest ago, so that this `share` of their memory is
    /// left.
    pub(super) fn drop_oldest(&mut self, share: f64) {
        self.0.drop_oldest(share);
    }
}

/// The mask of `shape` in a `frame`-sized picture, rasterized now unless it is
/// one of the `kept`. `None` for a drawing that is too large or too far away,
/// which libass leaves out.
pub(super) fn clip_mask(
    shape: &ClipShape,
    frame: (u32, u32),
    kept: &mut ClipMasks,
    raster: &mut Rasterizer,
) -> Option<Arc<ShapeMask>> {
    let Some(outline) = &shape.outline else {
        return Some(Arc::default());
    };
    let outlines = Outlines::Glyph(Arc::clone(outline));
    let extent = outlines.extent()?;
    let (across, down) = (shape.scale.0 * UNITS, shape.scale.1 * UNITS);
    let matrix = Matrix([[across, 0.0, 0.0], [0.0, down, 0.0], [0.0, 0.0, 1.0]]);
    let map = GlyphMap::new(&matrix, extent)?;
    let (steps, place) = (map.steps()?, map.place((0.0, 0.0))?);
    let key = (outline.id(), steps, place, frame);
    if let Some(mask) = kept.0.get(&key) {
        return Some(Arc::clone(mask));
    }
    let size = |length: u32| i32::try_from(length).unwrap_or(i32::MAX);
    let shape = GlyphShape::new(outlines, extent, steps, place);
    let drawn = shape.drawn_within((0, 0, size(frame.0), size(frame.1)), raster);
    let mask =
        Arc::new(drawn.map_or_else(ShapeMask::default, |drawn| ShapeMask::new(drawn, raster)));
    let size = size_of_val(&key) + mask.size();
    kept.0.store(key, Arc::clone(&mask), size);
    Some(mask)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tiny_skia::{PathBuilder, Rect};

    use super::{ClipMasks, ClipShape, ShapeMask};
    use crate::backends::coverage::RenderBitmap;
    use crate::backends::pixel_memory::PixelMemory;
    use crate::pipeline::outline::SourceOutline;

    /// A clip to a square of 8 units, drawn `scale` pixels to a unit.
    fn square(outline: &Arc<SourceOutline>, scale: f64) -> ClipShape {
        ClipShape::new(Some(outline), 1, (scale, scale), false)
    }

    fn clip_mask(shape: &ClipShape, frame: (u32, u32)) -> Option<Arc<ShapeMask>> {
        super::clip_mask(
            shape,
            frame,
            &mut ClipMasks::default(),
            &mut Default::default(),
        )
    }

    fn outline() -> Arc<SourceOutline> {
        let rect = Rect::from_xywh(0.0, 0.0, 512.0, 512.0).expect("square");
        Arc::new(SourceOutline::new(&PathBuilder::from_rect(rect)).expect("outline"))
    }

    /// What `mask` leaves of the second row of a covered 20 by 20 frame.
    fn second_row(mask: &ShapeMask) -> Vec<u8> {
        let frame = RenderBitmap::Coverage {
            width: 20,
            height: 20,
            coverage: Arc::new(vec![255; 400]),
            x: 0,
            y: 0,
            color: [0; 4],
        };
        match mask.clip_bitmap(frame, false, &mut PixelMemory::default()) {
            Some(RenderBitmap::Coverage {
                width, coverage, ..
            }) => coverage
                .chunks(width as usize)
                .nth(1)
                .unwrap_or_default()
                .to_vec(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_mask_is_rasterized_once_for_each_shape_and_frame() {
        let outline = outline();
        let mut kept = ClipMasks::default();
        let mut raster = Default::default();
        let mut mask = |scale, frame| {
            super::clip_mask(&square(&outline, scale), frame, &mut kept, &mut raster).expect("mask")
        };
        let first = mask(1.0, (20, 20));
        assert!(Arc::ptr_eq(&first, &mask(1.0, (20, 20))));
        assert!(!Arc::ptr_eq(&first, &mask(1.0, (5, 5))));
        assert!(!Arc::ptr_eq(&first, &mask(1.1, (20, 20))));
    }

    /// At 1.11 pixels to a unit the square's right edge is 8.88 pixels from the
    /// left one. Its middle is at 35.5 steps, which become 36, and 44.4 steps
    /// from the edges with the room of a unit, which become 44.
    #[test]
    fn the_edges_are_at_whole_steps_from_the_middle() {
        let mask = clip_mask(&square(&outline(), 1.11), (20, 20)).expect("mask");
        let right = 36.0 / 8.0 + 44.0 / 8.0 * 4.0 / 5.0;
        let row = second_row(&mask);
        let covered: u32 = row.iter().map(|&coverage| u32::from(coverage)).sum();
        let left = f64::from(row[0]) / 255.0;
        assert!((left - 0.9).abs() < 0.02, "{row:?}");
        assert!((f64::from(covered) / 255.0 - (right - 0.1)).abs() < 0.02);
    }

    #[test]
    fn a_drawing_without_a_size_leaves_nothing() {
        for shape in [
            square(&outline(), 0.001),
            ClipShape::new(None, 1, (1.0, 1.0), false),
        ] {
            let mask = clip_mask(&shape, (20, 20)).expect("mask");
            let row = second_row(&mask);
            assert!(row.iter().all(|&coverage| coverage == 0), "{row:?}");
        }
    }

    #[test]
    fn a_drawing_that_is_too_large_clips_nothing() {
        assert!(clip_mask(&square(&outline(), 20_000.0), (20, 20)).is_some());
        assert!(clip_mask(&square(&outline(), 30_000.0), (20, 20)).is_none());
    }
}
