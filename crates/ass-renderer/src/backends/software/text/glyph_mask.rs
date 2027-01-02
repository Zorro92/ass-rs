//! The masks of single glyphs and of their borders, and the cache of them.
//!
//! A glyph comes back in other words, lines and frames, often at the same size
//! and the same eighth of a pixel. As in libass (`get_bitmap_glyph`), it is
//! only rasterized once for all of them, and so is a border around it.

use std::sync::Arc;

use crate::backends::coverage::{ops::Positioned, CoverageTile, Drawn, PixelArea};
use crate::backends::raster::Rasterizer;
use crate::backends::stroker::border_outlines;
use crate::backends::whole_path::WholePath;
use crate::pipeline::outline::SourceOutline;
use crate::utils::LimitedCache;

use super::glyph_map::Extent;
use super::step_map::StepMap;

/// The memory that the masks may take, as in libass.
const MAX_BYTES: usize = 128 << 20;

/// The memory that the outlines of borders may take.
const MAX_OUTLINE_BYTES: usize = 16 << 20;

/// How a border was made: the powers of two that the outline is made larger
/// by first, and the steps of the stroker that the border grows by.
pub(super) type BorderSteps = ((i32, i32), (i32, i32));

/// The number of an outline and how the border around it was made.
type BorderKey = (u64, BorderSteps);

/// The outlines of the two sides of a border.
type Sides = [Option<WholePath>; 2];

/// The masks and the borders made last.
pub(super) struct GlyphMasks {
    masks: LimitedCache<MaskKey, Option<Positioned>>,
    borders: LimitedCache<BorderKey, Arc<Sides>>,
    /// Where masks are drawn.
    pub(super) raster: Rasterizer,
}

impl Default for GlyphMasks {
    fn default() -> Self {
        Self {
            masks: LimitedCache::new(MAX_BYTES),
            borders: LimitedCache::new(MAX_OUTLINE_BYTES),
            raster: Rasterizer::default(),
        }
    }
}

impl GlyphMasks {
    /// The bytes that the masks and the borders take.
    pub(super) fn kept_bytes(&self) -> usize {
        self.masks.kept_bytes() + self.borders.kept_bytes()
    }

    /// Drop masks and borders if they take more than their limits, as is due
    /// between frames.
    pub(super) fn trim(&mut self) {
        self.masks.trim();
        self.borders.trim();
    }

    /// Drop the masks and borders used longest ago, so that this `share` of their
    /// memory is left.
    pub(super) fn drop_oldest(&mut self, share: f64) {
        self.masks.drop_oldest(share);
        self.borders.drop_oldest(share);
    }
}

/// The outlines that a mask covers the inside of.
#[derive(Clone)]
pub(super) enum Outlines {
    Glyph(Arc<SourceOutline>),
    Border(BorderKey, Arc<Sides>),
}

impl Outlines {
    /// The border around `outline`, from the `kept` ones or made now.
    pub(super) fn border(
        outline: &SourceOutline,
        steps: BorderSteps,
        kept: &mut GlyphMasks,
    ) -> Self {
        let key = (outline.id(), steps);
        let sides = kept.borders.get(&key).cloned().unwrap_or_else(|| {
            let sides = Arc::new(border_outlines(outline.whole(), steps.0, steps.1));
            let points = sides.iter().flatten().map(WholePath::size);
            let size = size_of_val(&key) + size_of_val(&*sides) + points.sum::<usize>();
            kept.borders.store(key, Arc::clone(&sides), size);
            sides
        });
        Self::Border(key, sides)
    }

    fn paths(&self) -> impl Iterator<Item = &WholePath> {
        let paths = match self {
            Self::Glyph(outline) => [Some(outline.whole()), None],
            Self::Border(_, sides) => [sides[0].as_ref(), sides[1].as_ref()],
        };
        paths.into_iter().flatten()
    }

    /// The box around the outlines, or `None` when nothing is left of them.
    pub(super) fn extent(&self) -> Option<Extent> {
        Extent::of(self.paths())
    }
}

/// Everything a mask depends on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct MaskKey {
    outline: u64,
    border: Option<BorderSteps>,
    map: StepMap,
    part: (u8, u8),
}

/// The shape of a glyph on the screen, or of its border.
#[derive(Clone)]
pub(super) struct GlyphShape {
    outlines: Outlines,
    extent: Extent,
    map: StepMap,
    /// How many eighths of a pixel the middle is from the corner of its pixel.
    part: (u8, u8),
    /// The pixel that the middle lies in.
    pub(super) pixel: (i32, i32),
}

impl GlyphShape {
    /// The shape that `map` makes of `outlines`, which fill this `extent`. Its
    /// middle is at `place`, in eighths of a pixel.
    pub(super) fn new(outlines: Outlines, extent: Extent, map: StepMap, place: (i32, i32)) -> Self {
        Self {
            outlines,
            extent,
            map,
            part: ((place.0 & 7) as u8, (place.1 & 7) as u8),
            pixel: (place.0 >> 3, place.1 >> 3),
        }
    }

    /// The pixels that the shape may cover.
    pub(super) fn area(&self) -> PixelArea {
        let area = self.map.projection(self.extent, self.part).area();
        let (left, top, right, bottom) = area;
        let (x, y) = self.pixel;
        (x + left, y + top, x + right, y + bottom)
    }

    /// Everything the mask of the shape depends on, but for its pixel.
    pub(super) fn key(&self) -> MaskKey {
        let (outline, border) = match &self.outlines {
            Outlines::Glyph(outline) => (outline.id(), None),
            Outlines::Border((outline, steps), _) => (*outline, Some(*steps)),
        };
        MaskKey {
            outline,
            border,
            map: self.map,
            part: self.part,
        }
    }

    /// The mask of the shape, from the `kept` ones or rasterized now.
    pub(super) fn mask(&self, kept: &mut GlyphMasks) -> Option<Positioned> {
        let key = self.key();
        let mask = kept.masks.get(&key).cloned().unwrap_or_else(|| {
            self.load(&mut kept.raster);
            let mask = CoverageTile::draw(&mut kept.raster, None);
            let pixels = mask.as_ref().map_or(0, |(tile, ..)| tile.data.capacity());
            let size = size_of_val(&key) + size_of_val(&mask) + pixels;
            kept.masks.store(key, mask.clone(), size);
            mask
        });
        let (tile, x, y) = mask?;
        Some((tile, x + self.pixel.0, y + self.pixel.1))
    }

    /// The part of the mask that lies in the area `cut`, rasterized now.
    pub(super) fn mask_within(
        &self,
        cut: PixelArea,
        raster: &mut Rasterizer,
    ) -> Option<Positioned> {
        Some(CoverageTile::of(self.drawn_within(cut, raster)?, raster))
    }

    /// The same part in the rows that it is drawn in.
    pub(super) fn drawn_within(&self, cut: PixelArea, raster: &mut Rasterizer) -> Option<Drawn> {
        let (x, y) = self.pixel;
        let cut = (cut.0 - x, cut.1 - y, cut.2 - x, cut.3 - y);
        self.load(raster);
        let mut drawn = Drawn::new(raster, Some(cut))?;
        drawn.corner = (drawn.corner.0 + x, drawn.corner.1 + y);
        Some(drawn)
    }

    /// Go on in `raster` with the outlines on the screen, in 64ths from the pixel
    /// of the middle.
    fn load(&self, raster: &mut Rasterizer) {
        let projection = self.map.projection(self.extent, self.part);
        raster.set(self.outlines.paths(), |(x, y)| {
            projection.place((x.into(), y.into()))
        });
    }

    /// The pixels of libass's whole mask, or `None` for one that it does not
    /// make.
    pub(super) fn whole(&self, raster: &mut Rasterizer) -> Option<PixelArea> {
        self.load(raster);
        let (area, (x, y)) = (CoverageTile::area(raster)?, self.pixel);
        Some((area.0 + x, area.1 + y, area.2 + x, area.3 + y))
    }
}

#[cfg(test)]
impl GlyphShape {
    /// The box around the first outline on the screen, in 64ths from the pixel of
    /// the middle.
    pub(super) fn bounds(&self) -> Option<[i32; 4]> {
        let projection = self.map.projection(self.extent, self.part);
        let outline = self.outlines.paths().next()?;
        let drawn = outline.map(|(x, y)| projection.place((x.into(), y.into())));
        drawn?.bounds()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tiny_skia::{PathBuilder, Rect};

    use super::{Extent, GlyphMasks, GlyphShape, Outlines, Positioned, SourceOutline, StepMap};

    /// A square of 80 units, 10 steps from its middle to where its sides are
    /// with their room.
    fn square() -> (Arc<SourceOutline>, StepMap) {
        let square = Rect::from_xywh(0.0, 0.0, 80.0, 80.0).expect("square");
        let outline = SourceOutline::new(&PathBuilder::from_rect(square)).expect("outline");
        let map = StepMap {
            turn: [[13, 0], [0, 13]],
            tilt: [0, 0],
        };
        (Arc::new(outline), map)
    }

    fn shape(outlines: Outlines, map: StepMap, place: (i32, i32)) -> GlyphShape {
        let extent: Extent = outlines.extent().expect("extent");
        GlyphShape::new(outlines, extent, map, place)
    }

    fn is_same_mask(a: &Positioned, b: &Positioned) -> bool {
        Arc::ptr_eq(&a.0.data, &b.0.data)
    }

    #[test]
    fn a_glyph_whole_pixels_away_has_the_same_mask() {
        let (outline, map) = square();
        let mut kept = GlyphMasks::default();
        let mut mask =
            |place| shape(Outlines::Glyph(Arc::clone(&outline)), map, place).mask(&mut kept);
        let here = mask((5, -3)).expect("mask");
        let there = mask((5 + 16, -3 - 8)).expect("mask");
        assert!(is_same_mask(&here, &there));
        assert_eq!((there.1 - here.1, there.2 - here.2), (2, -1));
        assert!(!is_same_mask(&here, &mask((6, -3)).expect("mask")));
    }

    #[test]
    fn a_border_is_kept_for_its_steps() {
        let (outline, map) = square();
        let mut kept = GlyphMasks::default();
        let mut mask = |steps| {
            let border = Outlines::border(&outline, ((0, 0), (steps, steps)), &mut kept);
            shape(border, map, (0, 0)).mask(&mut kept).expect("mask")
        };
        let masks = [mask(3), mask(3), mask(4)];
        assert!(is_same_mask(&masks[0], &masks[1]));
        assert!(!is_same_mask(&masks[0], &masks[2]));
        let glyph = shape(Outlines::Glyph(Arc::clone(&outline)), map, (0, 0)).mask(&mut kept);
        assert!(!is_same_mask(&masks[0], &glyph.expect("mask")));
    }

    #[test]
    fn a_part_of_a_mask_is_at_its_place() {
        let (outline, map) = square();
        let shape = shape(Outlines::Glyph(outline), map, (80, 160));
        let (left, top, right, bottom) = shape.area();
        assert!(left <= 9 && top <= 19 && right >= 11 && bottom >= 21);
        let mut kept = GlyphMasks::default();
        let (whole, x, y) = shape.mask(&mut kept).expect("mask");
        let (part, part_x, part_y) = shape
            .mask_within((10, 20, 11, 21), &mut kept.raster)
            .expect("mask");
        assert_eq!((part.width, part.height, part_x, part_y), (1, 1, 10, 20));
        let at = (20 - y) * whole.width as i32 + 10 - x;
        assert_eq!(part.data[0], whole.data[at as usize]);
    }
}
