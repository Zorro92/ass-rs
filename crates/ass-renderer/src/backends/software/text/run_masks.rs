//! The coverage masks of a text run and their cache.
//!
//! The masks are what libass composes for a run (`ass_composite_construct`):
//! the glyphs' fill, the whole bordered glyphs, and a shadow that is a moved
//! copy of the border, or of the fill without one. `\blur` and `\be` soften
//! the border, and the fill only when there is no border or boxes in its place. Colour, alpha and
//! position are left out, so a run that moves, fades or changes colour is
//! rasterized once. So is a run whose blur is animated: its sharp masks are
//! kept as well.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::backends::blur;
use crate::backends::coverage::{ops, ops::Positioned, CoverageTile, PixelArea};
use crate::utils::LimitedCache;

use super::effects::RunEffects;
use super::glyph_mask::{GlyphMasks, GlyphShape};
use super::placement::{GlyphShapes, Placement, ShapesKey};
use super::window::Window;

/// The memory that the masks may take, as in libass: a run whose shape is
/// animated has new masks in every frame.
const MAX_BYTES: usize = 64 << 20;

/// Everything a run's masks depend on.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct RunKey {
    glyphs: Vec<ShapesKey>,
    /// The steps of the blur across and down.
    blur: (u32, u32),
    edge_blur: u32,
    is_bordered: bool,
    is_boxed: bool,
}

impl RunKey {
    pub(super) fn new(run: &RunEffects, placement: &Placement) -> Self {
        Self {
            glyphs: placement.shapes.iter().map(GlyphShapes::key).collect(),
            blur: (blur::blur_step(run.blur.0), blur::blur_step(run.blur.1)),
            edge_blur: run.edge_blur,
            is_bordered: run.is_bordered(),
            is_boxed: run.boxed,
        }
    }

    /// The key of the same run without `\blur` and `\be`, unless it has none.
    pub(super) fn sharp(&self) -> Option<Self> {
        let is_soft = self.blur != (0, 0) || self.edge_blur > 0;
        is_soft.then(|| Self {
            blur: (0, 0),
            edge_blur: 0,
            ..self.clone()
        })
    }

    /// The memory that the key takes, in bytes.
    fn size(&self) -> usize {
        size_of::<Self>() + size_of_val(self.glyphs.as_slice())
    }
}

/// A shadow moved by part of a pixel.
struct MovedShadow {
    /// 64ths of a pixel to the right and down.
    part: (u8, u8),
    /// Whether it keeps the area under the fill.
    under_fill: bool,
    mask: Positioned,
}

/// The masks of one run, placed from the pixel of its [`Placement`].
#[derive(Default)]
pub(super) struct RunMasks {
    pub(super) fill: Option<Positioned>,
    /// The bordered glyphs, with the area under the fill, or the boxes.
    border: Option<Positioned>,
    /// Whether the run has a border, even if it is too wide to be drawn.
    is_bordered: bool,
    /// Whether the run has boxes in place of a border, even if none of them
    /// can be drawn.
    is_boxed: bool,
    /// `border` with the fill cut out of it, once it is needed.
    cut_border: OnceLock<Option<Positioned>>,
    /// The last shadow that was moved by part of a pixel.
    shadow: Mutex<Option<MovedShadow>>,
    /// The part that was rasterized of a run too large for whole masks.
    pub(super) cut: Option<PixelArea>,
    /// Whether libass's mask of what casts the shadow is wider and taller than
    /// this one.
    has_room: (bool, bool),
}

impl RunMasks {
    /// Rasterize the sharp masks of the shapes of a run, or what shows of them
    /// in the `window` if they are large. Glyphs come from the `kept` ones if
    /// they can.
    pub(super) fn new(
        shapes: &[GlyphShapes],
        run: &RunEffects,
        window: &Window,
        kept: &mut GlyphMasks,
    ) -> Self {
        let fills = shapes.iter().filter_map(|shapes| shapes.fill.as_ref());
        let borders = shapes.iter().filter_map(|shapes| shapes.border.as_ref());
        let cut = window.cut(fills.clone().chain(borders.clone()));
        let steps = blur::blur_reach(run.blur).map(|(x, y)| (x.period, y.period));
        let (fill, fill_room) = composed(fills, cut, steps, kept).unzip();
        let (border, border_room) = composed(borders, cut, steps, kept).unzip();
        Self {
            fill,
            border,
            is_bordered: run.is_bordered(),
            is_boxed: run.boxed,
            cut,
            has_room: border_room.or(fill_room).unwrap_or_default(),
            ..Self::default()
        }
    }

    /// These sharp masks softened by the run's `\blur` and `\be`: the border,
    /// or the fill without one, or both the fill and the boxes behind it.
    pub(super) fn softened(&self, run: &RunEffects) -> Self {
        let soften = |mask: &Option<Positioned>| {
            Some(blur::blur_tile(mask.clone()?, run.blur, run.edge_blur))
        };
        let fill = if self.is_bordered {
            self.fill.clone()
        } else {
            soften(&self.fill)
        };
        Self {
            fill,
            border: soften(&self.border),
            is_bordered: self.is_bordered,
            is_boxed: self.is_boxed,
            cut: self.cut,
            has_room: self.has_room,
            ..Self::default()
        }
    }

    /// The memory that the masks take once all of them are needed, in bytes.
    pub(super) fn max_size(&self) -> usize {
        let size = |mask: &Option<Positioned>| mask.as_ref().map_or(0, |mask| mask.0.data.len());
        let (fill, border) = (size(&self.fill), size(&self.border));
        size_of::<Self>() + fill + border * 2 + fill.max(border)
    }

    /// The border, with the fill cut out unless it stays `under_fill`.
    pub(super) fn border(&self, under_fill: bool) -> Option<&Positioned> {
        if under_fill {
            return self.border.as_ref();
        }
        self.cut_border
            .get_or_init(|| {
                let border = self.border.as_ref()?;
                Some(match &self.fill {
                    Some(fill) => ops::cut_fill(border, fill),
                    None => border.clone(),
                })
            })
            .as_ref()
    }

    /// The shadow at `offset` from the run, with the fill cut out unless it
    /// stays `under_fill`. Without a border and the area under the fill there
    /// is none, and neither is there one of a border or boxes that are too
    /// large to be drawn.
    pub(super) fn shadow(&self, offset: (f64, f64), under_fill: bool) -> Option<Positioned> {
        let source = match &self.border {
            Some(_) => self.border(under_fill)?,
            None if self.is_bordered || self.is_boxed || !under_fill => return None,
            None => self.fill.as_ref()?,
        };
        let (x, part_x) = shadow_offset(offset.0);
        let (y, part_y) = shadow_offset(offset.1);
        let part = (part_x, part_y);
        let (tile, left, top) = if part == (0, 0) {
            source.clone()
        } else {
            let mut last = self.shadow.lock().unwrap_or_else(PoisonError::into_inner);
            let is_same =
                |moved: &MovedShadow| (moved.part, moved.under_fill) == (part, under_fill);
            if !last.as_ref().is_some_and(is_same) {
                *last = None;
            }
            last.get_or_insert_with(|| MovedShadow {
                part,
                under_fill,
                mask: ops::shift(source, part, self.has_room),
            })
            .mask
            .clone()
        };
        Some((tile, left + x, top + y))
    }
}

/// The masks of `shapes` together, or what lies of them in the area `cut`.
/// Where some cover a part of the same pixel, it is covered by all these parts.
/// For a blur, a cut mask starts a multiple of these `steps` from the corner of
/// the whole one. Also tells where libass's mask is larger, or, of a cut mask,
/// where the whole one may be.
fn composed<'a>(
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

/// A shadow offset in whole pixels and the 64ths of a pixel left over, to the
/// nearest eighth of a pixel as in libass.
fn shadow_offset(offset: f64) -> (i32, u8) {
    let eighths = ((offset * 64.0).round_ties_even() as i32).saturating_add(3) >> 3;
    (eighths >> 3, (eighths & 7) as u8 * 8)
}

/// The masks of the runs drawn last.
pub(super) struct RunCache(LimitedCache<RunKey, RunMasks>);

impl Default for RunCache {
    fn default() -> Self {
        Self(LimitedCache::new(MAX_BYTES))
    }
}

impl RunCache {
    /// The masks for `key`, if any that hold what shows in the `window`.
    pub(super) fn get(&mut self, key: &RunKey, window: &Window) -> Option<Arc<RunMasks>> {
        self.0.get(key).filter(|masks| window.shows(masks.cut))
    }

    /// Keep `masks` for `key`.
    pub(super) fn store(&mut self, key: RunKey, masks: &Arc<RunMasks>) {
        let size = key.size() + masks.max_size();
        self.0.store(key, Arc::clone(masks), size);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Arc;

    use tiny_skia::{PathBuilder, Rect};

    use super::{composed, shadow_offset, GlyphMasks, GlyphShape};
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

    #[test]
    fn a_shadow_offset_is_a_whole_number_of_eighths() {
        for (offset, expected) in [
            (0.0, (0, 0)),
            (2.0, (2, 0)),
            (2.5, (2, 32)),
            (-0.25, (-1, 48)),
            (0.0625, (0, 0)),
            (0.08, (0, 8)),
            (0.96, (1, 0)),
            (-3.0, (-3, 0)),
        ] {
            assert_eq!(shadow_offset(offset), expected, "{offset}");
        }
    }
}
