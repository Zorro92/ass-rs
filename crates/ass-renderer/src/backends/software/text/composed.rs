//! The masks of the glyphs of a run put together, as libass does it
//! (`ass_composite_construct`).

use std::sync::Arc;

use crate::backends::coverage::{ops, ops::Positioned, size, CoverageTile, PixelArea};
use crate::backends::raster::{has_mask, Rasterizer};

use super::glyph_mask::{GlyphMasks, GlyphShape};
use super::window::Cut;

/// The masks of some glyphs together.
pub(super) struct Composed {
    /// Their mask, or what was cut out of it.
    pub(super) mask: Positioned,
    /// Whether libass's mask is wider and taller than this one, or, for a cut
    /// one, whether it may be.
    pub(super) has_room: (bool, bool),
    /// The width and height of the whole mask.
    pub(super) size: (i64, i64),
}

/// The masks of `shapes` together, or what lies of them in the area of `cut`.
/// Where some cover a part of the same pixel, it is covered by all these parts.
/// For a blur, a cut mask starts a multiple of the steps from the corner of the
/// whole one.
pub(super) fn composed<'a>(
    shapes: impl Iterator<Item = &'a GlyphShape> + Clone,
    cut: Option<Cut>,
    kept: &mut GlyphMasks,
) -> Option<Composed> {
    let Some(Cut { area: cut, steps }) = cut else {
        let masks: Vec<_> = shapes.filter_map(|shape| shape.mask(kept)).collect();
        let mask = ops::sum(&masks, &mut kept.raster.memory)?;
        return Some(Composed {
            has_room: ops::has_room(&masks),
            size: (mask.0.width.into(), mask.0.height.into()),
            mask,
        });
    };
    let whole = shapes
        .clone()
        .filter_map(|shape| shape.whole(&mut kept.raster))
        .reduce(around)?;
    let size = size(whole);
    if !has_mask(size) {
        return None;
    }
    let mask = match steps {
        Some(steps) => {
            let start = |cut: i32, whole: i32, step: i32| {
                let start = cut - (cut - whole).max(0) % step;
                start.max(whole)
            };
            let left = start(cut.0, whole.0, steps.0);
            let top = start(cut.1, whole.1, steps.1);
            let mask = parts(shapes, (left, top, cut.2, cut.3), &mut kept.raster)?;
            let first_pixel = CoverageTile {
                width: 1,
                height: 1,
                data: Arc::new(vec![0]),
            };
            ops::sum(&[mask, (first_pixel, left, top)], &mut kept.raster.memory)?
        }
        None => parts(shapes, cut, &mut kept.raster)?,
    };
    Some(Composed {
        mask,
        has_room: (true, true),
        size,
    })
}

/// What the masks of `shapes` have in the area `cut`.
fn parts<'a>(
    shapes: impl Iterator<Item = &'a GlyphShape>,
    cut: PixelArea,
    raster: &mut Rasterizer,
) -> Option<Positioned> {
    let mut masks = Vec::new();
    for mask in shapes.filter_map(|shape| shape.mask_within(cut, raster)) {
        if ops::covers(&mask, cut) {
            return Some(mask);
        }
        masks.push(mask);
    }
    ops::sum(&masks, &mut raster.memory)
}

/// The smallest area with both `a` and `b` in it.
pub(super) fn around(a: PixelArea, b: PixelArea) -> PixelArea {
    let (left, top) = (a.0.min(b.0), a.1.min(b.1));
    (left, top, a.2.max(b.2), a.3.max(b.3))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Arc;

    use tiny_skia::{PathBuilder, Rect};

    use super::{composed, parts, Cut, GlyphMasks, GlyphShape};
    use crate::backends::software::text::glyph_mask::Outlines;
    use crate::backends::software::text::step_map::StepMap;
    use crate::pipeline::outline::SourceOutline;

    /// A square around the corner of this pixel, with a mask of 16 by 16 pixels.
    fn square(pixel: (i32, i32)) -> GlyphShape {
        let square = Rect::from_xywh(0.0, 0.0, 64.0, 64.0).expect("square");
        let outline = SourceOutline::new(&PathBuilder::from_rect(square)).expect("outline");
        let outlines = Outlines::Glyph(Arc::new(outline));
        let extent = outlines.extent().expect("extent");
        let map = StepMap {
            turn: [[80, 0], [0, 80]],
            tilt: [0, 0],
        };
        let place = (pixel.0 * 8, pixel.1 * 8);
        GlyphShape::new(outlines, extent, map, place)
    }

    /// The mask of both squares has rows of 40,032 bytes.
    #[test]
    fn nothing_is_drawn_of_shapes_that_are_too_far_apart() {
        let size = |down| {
            let shapes = [square((0, 0)), square((40_000, down))];
            let cut = Cut {
                area: (-50, -50, 50, 50),
                steps: None,
            };
            let composed = composed(shapes.iter(), Some(cut), &mut GlyphMasks::default())?;
            Some(composed.size)
        };
        assert_eq!(size(53_628), Some((40_016, 53_644)));
        assert_eq!(size(53_629), None);
    }

    #[test]
    fn nothing_is_drawn_after_a_shape_that_fills_the_area() {
        let shapes = vec![square((0, 0)); 3];
        let coverage = |cut| {
            let drawn = Cell::new(0);
            let shapes = shapes.iter().inspect(|_| drawn.set(drawn.get() + 1));
            let (tile, ..) = parts(shapes, cut, &mut Default::default()).expect("mask");
            (
                drawn.get(),
                tile.data.iter().all(|&coverage| coverage == 255),
            )
        };
        assert_eq!(coverage((-1, -1, 2, 2)), (1, true));
        assert_eq!(coverage((-1, -1, 90, 2)), (3, false));
    }
}
