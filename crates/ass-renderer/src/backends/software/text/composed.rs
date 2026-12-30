//! The masks of the glyphs of a run put together, as libass does it
//! (`ass_composite_construct`).

use std::sync::Arc;

use crate::backends::coverage::{ops, ops::Positioned, CoverageTile, PixelArea};

use super::glyph_mask::{GlyphMasks, GlyphShape};

/// The masks of `shapes` together, or what lies of them in the area `cut`.
/// Where some cover a part of the same pixel, it is covered by all these parts.
/// For a blur, a cut mask starts a multiple of these `steps` from the corner of
/// the whole one. Also tells where libass's mask is larger, or, of a cut mask,
/// where the whole one may be.
pub(super) fn composed<'a>(
    shapes: impl Iterator<Item = &'a GlyphShape> + Clone,
    cut: Option<PixelArea>,
    steps: Option<(i32, i32)>,
    kept: &mut GlyphMasks,
) -> Option<(Positioned, (bool, bool))> {
    const CONTINUES: (bool, bool) = (true, true);
    let Some(cut) = cut else {
        let masks: Vec<_> = shapes.filter_map(|shape| shape.mask(kept)).collect();
        return Some((ops::sum(&masks)?, ops::has_room(&masks)));
    };
    if let Some(steps) = steps {
        let corners = shapes.clone().filter_map(GlyphShape::corner);
        let corner = corners.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1)))?;
        let start = |cut: i32, corner: i32, step: i32| cut - (cut - corner).max(0) % step;
        let left = start(cut.0, corner.0, steps.0).max(corner.0);
        let top = start(cut.1, corner.1, steps.1).max(corner.1);
        let (mask, _) = composed(shapes, Some((left, top, cut.2, cut.3)), None, kept)?;
        let first_pixel = CoverageTile {
            width: 1,
            height: 1,
            data: Arc::new(vec![0]),
        };
        return Some((ops::sum(&[mask, (first_pixel, left, top)])?, CONTINUES));
    }
    let mut masks = Vec::new();
    for mask in shapes.filter_map(|shape| shape.mask_within(cut)) {
        if ops::covers(&mask, cut) {
            return Some((mask, CONTINUES));
        }
        masks.push(mask);
    }
    Some((ops::sum(&masks)?, CONTINUES))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Arc;

    use tiny_skia::{PathBuilder, Rect};

    use super::{composed, GlyphMasks, GlyphShape};
    use crate::backends::software::text::glyph_mask::Outlines;
    use crate::backends::software::text::step_map::StepMap;
    use crate::pipeline::outline::SourceOutline;

    #[test]
    fn nothing_is_drawn_after_a_shape_that_fills_the_area() {
        let square = Rect::from_xywh(0.0, 0.0, 64.0, 64.0).expect("square");
        let outline = SourceOutline::new(&PathBuilder::from_rect(square)).expect("outline");
        let outlines = Outlines::Glyph(Arc::new(outline));
        let extent = outlines.extent().expect("extent");
        let map = StepMap {
            turn: [[80, 0], [0, 80]],
            tilt: [0, 0],
        };
        let shapes = vec![GlyphShape::new(outlines, extent, map, (0, 0)); 3];
        let coverage = |cut| {
            let drawn = Cell::new(0);
            let shapes = shapes.iter().inspect(|_| drawn.set(drawn.get() + 1));
            let ((tile, ..), _) =
                composed(shapes, cut, None, &mut GlyphMasks::default()).expect("mask");
            (
                drawn.get(),
                tile.data.iter().all(|&coverage| coverage == 255),
            )
        };
        assert_eq!(coverage(Some((-1, -1, 2, 2))), (1, true));
        assert_eq!(coverage(Some((-1, -1, 90, 2))), (3, false));
        assert_eq!(coverage(None), (3, false));
    }
}
