//! The masks of single glyphs and of their borders, and the cache of them.
//!
//! A glyph comes back in other words, lines and frames, often at the same size
//! and the same eighth of a pixel. As in libass (`get_bitmap_glyph`), it is
//! only rasterized once for all of them, and so is a border around it.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use tiny_skia::Path;

use crate::backends::coverage::{ops::Positioned, PixelArea};
use crate::backends::software::mask_cache::MaskCache;
use crate::backends::stroker::border_outlines;
use crate::pipeline::outline::SourceOutline;

use super::glyph_map::Extent;
use super::step_map::StepMap;
use super::window::rasterize;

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
type Sides = [Option<Path>; 2];

/// The outlines that a mask covers the inside of.
#[derive(Clone)]
pub(super) enum Outlines {
    Glyph(Arc<SourceOutline>),
    Border(BorderKey, Rc<Sides>),
}

impl Outlines {
    /// The border around `outline`.
    pub(super) fn border(outline: &SourceOutline, steps: BorderSteps) -> Self {
        let key = (outline.id(), steps);
        let cached = BORDERS.with(|cache| cache.borrow_mut().get(&key));
        let sides = cached.unwrap_or_else(|| {
            let sides = Rc::new(border_outlines(outline.path(), steps.0, steps.1));
            let points = sides.iter().flatten().map(Path::len).sum::<usize>();
            let size = size_of_val(&key) + size_of_val(&*sides) + points * POINT_BYTES;
            BORDERS.with(|cache| cache.borrow_mut().store(key, Rc::clone(&sides), size));
            sides
        });
        Self::Border(key, sides)
    }

    fn paths(&self) -> impl Iterator<Item = &Path> {
        let paths = match self {
            Self::Glyph(outline) => [Some(outline.path()), None],
            Self::Border(_, sides) => [sides[0].as_ref(), sides[1].as_ref()],
        };
        paths.into_iter().flatten()
    }

    /// The box around the outlines, or `None` when nothing is left of them.
    pub(super) fn extent(&self) -> Option<Extent> {
        Extent::of(self.paths())
    }
}

/// The bytes that a point of a path takes at most, with its verb.
const POINT_BYTES: usize = 9;

/// Everything a mask depends on.
#[derive(Clone, PartialEq, Eq, Hash)]
struct MaskKey {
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
        let (left, top, right, bottom) = self.map.projection(self.extent).area();
        let (x, y) = self.pixel;
        (x + left, y + top, x + right + 1, y + bottom + 1)
    }

    /// The mask of the shape, from the cache or rasterized now.
    pub(super) fn mask(&self) -> Option<Positioned> {
        let (outline, border) = match &self.outlines {
            Outlines::Glyph(outline) => (outline.id(), None),
            Outlines::Border((outline, steps), _) => (*outline, Some(*steps)),
        };
        let key = MaskKey {
            outline,
            border,
            map: self.map,
            part: self.part,
        };
        let cached = MASKS.with(|cache| cache.borrow_mut().get(&key));
        let mask = cached.unwrap_or_else(|| {
            let mask = Rc::new(self.rasterized(None));
            let pixels = mask
                .as_ref()
                .as_ref()
                .map_or(0, |(tile, ..)| tile.data.len());
            let size = size_of_val(&key) + size_of_val(&*mask) + pixels;
            MASKS.with(|cache| cache.borrow_mut().store(key, Rc::clone(&mask), size));
            mask
        });
        let (tile, x, y) = mask.as_ref().clone()?;
        Some((tile, x + self.pixel.0, y + self.pixel.1))
    }

    /// The part of the mask that lies in the area `cut`, rasterized now.
    pub(super) fn mask_within(&self, cut: PixelArea) -> Option<Positioned> {
        let (x, y) = self.pixel;
        let cut = (cut.0 - x, cut.1 - y, cut.2 - x, cut.3 - y);
        let (tile, left, top) = self.rasterized(Some(cut))?;
        Some((tile, left + x, top + y))
    }

    /// The outlines on the screen from the pixel of the middle.
    pub(super) fn drawn(&self) -> impl Iterator<Item = Path> + '_ {
        let projection = self.map.projection(self.extent);
        let sides = self.outlines.paths();
        sides.filter_map(move |side| projection.outline(side, self.part))
    }

    /// The mask from the pixel of the middle, or the part of it in the area
    /// `cut`: what any of the outlines covers.
    fn rasterized(&self, cut: Option<PixelArea>) -> Option<Positioned> {
        let mut outlines = self.drawn();
        let first = outlines.next()?;
        rasterize(&first, outlines.next().as_ref(), cut)
    }
}

std::thread_local! {
    static MASKS: RefCell<MaskCache<MaskKey, Option<Positioned>>> =
        RefCell::new(MaskCache::new(MAX_BYTES));
    static BORDERS: RefCell<MaskCache<BorderKey, Sides>> =
        RefCell::new(MaskCache::new(MAX_OUTLINE_BYTES));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tiny_skia::{PathBuilder, Rect};

    use super::{Extent, GlyphShape, Outlines, Positioned, SourceOutline, StepMap};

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
        let mask = |place| shape(Outlines::Glyph(Arc::clone(&outline)), map, place).mask();
        let here = mask((5, -3)).expect("mask");
        let there = mask((5 + 16, -3 - 8)).expect("mask");
        assert!(is_same_mask(&here, &there));
        assert_eq!((there.1 - here.1, there.2 - here.2), (2, -1));
        assert!(!is_same_mask(&here, &mask((6, -3)).expect("mask")));
    }

    #[test]
    fn a_border_is_kept_for_its_steps() {
        let (outline, map) = square();
        let mask = |steps| {
            let border = Outlines::border(&outline, ((0, 0), (steps, steps)));
            shape(border, map, (0, 0)).mask().expect("mask")
        };
        assert!(is_same_mask(&mask(3), &mask(3)));
        assert!(!is_same_mask(&mask(3), &mask(4)));
        let glyph = shape(Outlines::Glyph(Arc::clone(&outline)), map, (0, 0)).mask();
        assert!(!is_same_mask(&mask(3), &glyph.expect("mask")));
    }

    #[test]
    fn a_part_of_a_mask_is_at_its_place() {
        let (outline, map) = square();
        let shape = shape(Outlines::Glyph(outline), map, (80, 160));
        let (left, top, right, bottom) = shape.area();
        assert!(left <= 9 && top <= 19 && right >= 11 && bottom >= 21);
        let (whole, x, y) = shape.mask().expect("mask");
        let (part, part_x, part_y) = shape.mask_within((10, 20, 11, 21)).expect("mask");
        assert_eq!((part.width, part.height, part_x, part_y), (1, 1, 10, 20));
        let at = (20 - y) * whole.width as i32 + 10 - x;
        assert_eq!(part.data[0], whole.data[at as usize]);
    }
}
