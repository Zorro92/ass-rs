//! Outlines as they are kept, before anything scales or turns them, and where
//! they go.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use tiny_skia::{Path, PathBuilder, Point, Rect, Transform};

use crate::backends::whole_path::WholePath;

/// The units in a pixel of a glyph at the size that libass loads its outline
/// at, or in the unit of a drawing.
pub(crate) const UNITS: f64 = 64.0;

/// An outline with its points at whole units, as libass keeps the ones of
/// glyphs and drawings.
#[derive(Debug)]
pub struct SourceOutline {
    /// A number that no other outline has, for cache keys.
    id: u64,
    whole: WholePath,
}

impl PartialEq for SourceOutline {
    fn eq(&self, other: &Self) -> bool {
        self.whole == other.whole
    }
}

impl SourceOutline {
    /// The outline `path`, which is in units, with its points moved to whole
    /// ones, or `None` when nothing is left of it.
    pub(crate) fn new(path: &Path) -> Option<Self> {
        Self::of(WholePath::of(path, 1.0))
    }

    /// The outline `whole`, or `None` for an empty one.
    pub(crate) fn of(whole: WholePath) -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        (!whole.is_empty()).then(|| Self {
            whole,
            id: NEXT.fetch_add(1, Ordering::Relaxed),
        })
    }

    /// The square from the origin to `(UNITS, UNITS)`, always the same one.
    pub(crate) fn square() -> Option<Arc<Self>> {
        static SQUARE: OnceLock<Option<Arc<SourceOutline>>> = OnceLock::new();
        let square = SQUARE.get_or_init(|| {
            let side = UNITS as f32;
            let square = Rect::from_xywh(0.0, 0.0, side, side)?;
            Self::new(&PathBuilder::from_rect(square)).map(Arc::new)
        });
        square.clone()
    }

    /// A number that no other outline has.
    pub(crate) const fn id(&self) -> u64 {
        self.id
    }

    /// The outline in units.
    pub(crate) const fn whole(&self) -> &WholePath {
        &self.whole
    }

    /// The outline in units, as close as `f32` comes to them.
    #[must_use]
    pub fn path(&self) -> Option<Path> {
        self.whole.path()
    }
}

/// Where the outline of a glyph goes, from the start of its run on the
/// baseline.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GlyphPlace {
    /// The width and height of the outline's units in pixels.
    pub(crate) scale: (f64, f64),
    /// The way from the pen to the origin of the scaled outline.
    pub(crate) offset: (f64, f64),
    pub(crate) pen: Point,
    /// How far above the baseline the line is that `\fax` leaves in place.
    pub(crate) ascent: f32,
}

/// The outline of a glyph, unless it draws nothing, and where it goes.
#[derive(Clone, Debug)]
pub(crate) struct PlacedOutline {
    pub(crate) outline: Option<Arc<SourceOutline>>,
    pub(crate) place: GlyphPlace,
}

impl PlacedOutline {
    /// The outline in pixels from the start of the run.
    pub(crate) fn path(&self) -> Option<Path> {
        let place = &self.place;
        let place = Transform::from_row(
            place.scale.0 as f32,
            0.0,
            0.0,
            place.scale.1 as f32,
            place.pen.x + place.offset.0 as f32,
            place.pen.y + place.offset.1 as f32,
        );
        self.outline.as_ref()?.path()?.transform(place)
    }

    /// The left and right edge in pixels from the start of the run.
    pub(crate) fn columns(&self) -> Option<(f32, f32)> {
        let [left, _, right, _] = self.outline.as_ref()?.whole().bounds()?;
        let place = &self.place;
        let column = |units: i32| {
            let from_pen = f64::from(units).mul_add(place.scale.0, place.offset.0);
            from_pen as f32 + place.pen.x
        };
        Some((column(left), column(right)))
    }
}

#[cfg(test)]
mod tests {
    use super::{GlyphPlace, PlacedOutline, SourceOutline};
    use tiny_skia::{PathBuilder, Point};

    #[test]
    fn points_are_at_whole_units() {
        let mut path = PathBuilder::new();
        path.move_to(0.4, -7.6);
        path.quad_to(3.5, 1.0, 9.9, 2.2);
        let outline = SourceOutline::new(&path.finish().expect("path")).expect("outline");
        assert_eq!(outline.whole().points(), [(0, -8), (4, 1), (10, 2)]);
    }

    #[test]
    fn every_outline_has_its_own_number() {
        let square = SourceOutline::square().expect("square");
        let copy = SourceOutline::of(square.whole().clone()).expect("outline");
        assert_eq!(*square, copy);
        assert_ne!(square.id, copy.id);
        assert_eq!(square.id, SourceOutline::square().expect("square").id);
    }

    #[test]
    fn the_scale_comes_before_the_offset_and_the_pen() {
        let placed = PlacedOutline {
            outline: SourceOutline::square(),
            place: GlyphPlace {
                scale: (0.5, 0.25),
                offset: (-2.0, -20.0),
                pen: Point::from_xy(100.0, 10.0),
                ascent: 0.0,
            },
        };
        let bounds = placed.path().expect("path").bounds();
        assert_eq!(placed.columns(), Some((98.0, 130.0)));
        assert_eq!((bounds.left(), bounds.right()), (98.0, 130.0));
        assert_eq!((bounds.top(), bounds.bottom()), (-10.0, 6.0));
    }
}
