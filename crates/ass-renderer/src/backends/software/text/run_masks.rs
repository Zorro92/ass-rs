//! The coverage masks of a text run and their cache.
//!
//! The masks are what libass composes for a run (`ass_composite_construct`):
//! the glyphs' fill, the whole bordered glyphs, and a shadow that is a moved
//! copy of the border, or of the fill without one. `\blur` and `\be` soften
//! the border, and the fill only when there is no border or boxes in its place. Colour, alpha and
//! position are left out, so a run that moves, fades or changes colour is
//! rasterized once. Of a run whose blur is animated, the masks of the glyphs are
//! kept, or its sharp masks if they are cut to the frame.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use smallvec::SmallVec;

use crate::backends::be_blur;
use crate::backends::blur;
use crate::backends::cascade_blur::BlurMemory;
use crate::backends::coverage::{ops, ops::Positioned};
use crate::backends::pixel_memory::PixelMemory;
use crate::backends::raster::has_mask;
use crate::utils::LimitedCache;

use super::composed::composed;
use super::effects::RunEffects;
use super::glyph_mask::GlyphMasks;
use super::placement::{GlyphShapes, Placement, ShapesKey};
use super::window::{Cut, Window};

/// The memory that the masks may take, as in libass: a run whose shape is
/// animated has new masks in every frame.
const MAX_BYTES: usize = 64 << 20;

/// Everything a run's masks depend on.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub(super) struct RunKey {
    glyphs: SmallVec<[ShapesKey; 1]>,
    /// The steps of the blur across and down.
    blur: (u32, u32),
    edge_blur: u32,
    is_bordered: bool,
    is_boxed: bool,
}

impl RunKey {
    /// Fill the key with the shapes of the current placement.
    pub(super) fn set(&mut self, run: &RunEffects, placement: &Placement) {
        self.glyphs.clear();
        self.glyphs
            .extend(placement.shapes.iter().map(GlyphShapes::key));
        self.blur = (blur::blur_step(run.blur.0), blur::blur_step(run.blur.1));
        self.edge_blur = run.edge_blur;
        self.is_bordered = run.is_bordered();
        self.is_boxed = run.boxed;
    }

    /// Only keep space for an ordinary run between lookups.
    pub(super) fn clear(&mut self) {
        if self.glyphs.capacity() > super::KEPT_GLYPHS {
            self.glyphs = SmallVec::new();
        } else {
            self.glyphs.clear();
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

    /// The memory that is kept for the key of the next run, in bytes.
    pub(super) fn kept_bytes(&self) -> usize {
        if self.glyphs.spilled() {
            self.glyphs.capacity() * size_of::<ShapesKey>()
        } else {
            0
        }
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
    pub(super) cut: Option<Cut>,
    /// Whether libass's mask of what casts the shadow is wider and taller than
    /// this one.
    has_room: (bool, bool),
    /// The width and height of the whole masks of the fill and the border.
    sizes: [(i64, i64); 2],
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
        let fill = composed(fills, cut, kept);
        let border = composed(borders, cut, kept);
        let last = border.as_ref().or(fill.as_ref());
        Self {
            has_room: last.map(|mask| mask.has_room).unwrap_or_default(),
            sizes: [&fill, &border].map(|mask| mask.as_ref().map_or((0, 0), |mask| mask.size)),
            fill: fill.map(|fill| fill.mask),
            border: border.map(|border| border.mask),
            is_bordered: run.is_bordered(),
            is_boxed: run.boxed,
            cut,
            ..Self::default()
        }
    }

    /// These sharp masks softened by the run's `\blur` and `\be`: the border,
    /// or the fill without one, or both the fill and the boxes behind it.
    ///
    /// As in libass, masks that are too large for a `\blur` have none, and
    /// nothing is drawn of ones that are too large once they have the room for a
    /// `\be`.
    pub(super) fn softened(
        &self,
        run: &RunEffects,
        blurs: &mut BlurMemory,
        memory: &mut PixelMemory,
    ) -> Self {
        let room = 2 * i64::from(be_blur::padding(run.edge_blur));
        let [fill_size, border_size] = self
            .sizes
            .map(|(width, height)| (width + room, height + room));
        let mut soften = |mask: &Option<Positioned>, size| {
            let mask = mask.clone().filter(|_| has_mask(size))?;
            let is_blurred = blur::can_blur(size, run.blur);
            let radius = if is_blurred { run.blur } else { (0.0, 0.0) };
            Some(blur::blur_tile(mask, radius, run.edge_blur, blurs, memory))
        };
        let fill = if self.is_bordered {
            self.fill.clone().filter(|_| has_mask(fill_size))
        } else {
            soften(&self.fill, fill_size)
        };
        Self {
            fill,
            border: soften(&self.border, border_size),
            is_bordered: self.is_bordered,
            is_boxed: self.is_boxed,
            cut: self.cut,
            has_room: self.has_room,
            sizes: self.sizes,
            ..Self::default()
        }
    }

    /// The memory that the masks take once those of the `run` are made, in bytes.
    pub(super) fn size(&self, run: &RunEffects) -> usize {
        let size =
            |mask: &Option<Positioned>| mask.as_ref().map_or(0, |mask| mask.0.data.capacity());
        let (fill, border) = (size(&self.fill), size(&self.border));
        let is_cut =
            run.border.is_some() && !run.under_fill.0 || run.shadow.is_some() && !run.under_fill.1;
        let cut_border = if is_cut && fill > 0 { border } else { 0 };
        let (x, y) = run.shadow_place();
        let is_moved = (x | y) & 63 != 0;
        let moved_shadow = if is_moved { fill.max(border) } else { 0 };
        size_of::<Self>() + fill + border + cut_border + moved_shadow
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

    /// The shadow at `offset` from the run in 64ths of a pixel, with the fill cut out unless it
    /// stays `under_fill`. Without a border and the area under the fill there
    /// is none, and neither is there one of a border or boxes that are too
    /// large to be drawn.
    pub(super) fn shadow(&self, offset: (i32, i32), under_fill: bool) -> Option<Positioned> {
        let source = match &self.border {
            Some(_) => self.border(under_fill)?,
            None if self.is_bordered || self.is_boxed || !under_fill => return None,
            None => self.fill.as_ref()?,
        };
        let (x, y) = (offset.0 >> 6, offset.1 >> 6);
        let part = ((offset.0 & 63) as u8, (offset.1 & 63) as u8);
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

/// The masks of the runs drawn last.
pub(super) struct RunCache(LimitedCache<RunKey, Arc<RunMasks>>);

impl Default for RunCache {
    fn default() -> Self {
        Self(LimitedCache::new(MAX_BYTES))
    }
}

impl RunCache {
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

    /// The masks for `key`, which is the one of the `run`, if any that hold what
    /// shows in the `window`.
    pub(super) fn get(
        &mut self,
        key: &RunKey,
        run: &RunEffects,
        window: &Window,
    ) -> Option<Arc<RunMasks>> {
        let size = |masks: &mut Arc<RunMasks>| key.size() + masks.size(run);
        let masks = self.0.get_growing(key, size)?;
        window.shows(masks.cut).then(|| Arc::clone(masks))
    }

    /// Keep `masks` for `key`, which is the one of the `run`.
    pub(super) fn store(&mut self, key: RunKey, run: &RunEffects, masks: &Arc<RunMasks>) {
        let size = key.size() + masks.size(run);
        self.0.store(key, Arc::clone(masks), size);
    }
}
