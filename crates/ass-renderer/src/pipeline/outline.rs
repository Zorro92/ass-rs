//! Outlines as they are kept, before anything scales or turns them, and where
//! they go.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use tiny_skia::{Path, PathBuilder, Point, Rect, Transform};

use crate::backends::geometry::map_points;

/// The units in a pixel of a glyph at the size that libass loads its outline
/// at, or in the unit of a drawing.
pub(crate) const UNITS: f64 = 64.0;

/// An outline with its points at whole units, as libass keeps the ones of
/// glyphs and drawings.
#[derive(Debug)]
pub struct SourceOutline {
    /// A number that no other outline has, for cache keys.
    id: u64,
    path: Path,
}

impl PartialEq for SourceOutline {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl SourceOutline {
    /// The outline `path`, which is in units, with its points moved to whole
    /// ones, or `None` when nothing is left of it.
    pub(crate) fn new(path: &Path) -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let whole = |point: Point| Some(Point::from_xy(point.x.round(), point.y.round()));
        Some(Self {
            path: map_points(path, whole)?,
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
    #[must_use]
    pub const fn path(&self) -> &Path {
        &self.path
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

/// An outline and where it goes.
#[derive(Clone, Debug)]
pub(crate) struct PlacedOutline {
    pub(crate) outline: Arc<SourceOutline>,
    pub(crate) place: GlyphPlace,
}

/// A [`PlacedOutline`] as bits.
pub(crate) type OutlineKey = (u64, [u64; 4], [u32; 3]);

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
        self.outline.path().clone().transform(place)
    }

    /// The left and right edge in pixels from the start of the run.
    pub(crate) fn columns(&self) -> (f32, f32) {
        let bounds = self.outline.path().bounds();
        let place = &self.place;
        let column = |units: f32| {
            let from_pen = f64::from(units).mul_add(place.scale.0, place.offset.0);
            from_pen as f32 + place.pen.x
        };
        (column(bounds.left()), column(bounds.right()))
    }

    /// The bits of all this, for a cache key.
    pub(crate) fn key(&self) -> OutlineKey {
        let GlyphPlace {
            scale: (width, height),
            offset: (x, y),
            pen,
            ascent,
        } = self.place;
        (
            self.outline.id,
            [width, height, x, y].map(f64::to_bits),
            [pen.x, pen.y, ascent].map(f32::to_bits),
        )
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
        let expected = [(0.0, -8.0), (4.0, 1.0), (10.0, 2.0)].map(|(x, y)| Point::from_xy(x, y));
        assert_eq!(outline.path().points(), expected);
    }

    #[test]
    fn every_outline_has_its_own_number() {
        let square = SourceOutline::square().expect("square");
        let copy = SourceOutline::new(square.path()).expect("outline");
        assert_eq!(*square, copy);
        assert_ne!(square.id, copy.id);
        assert_eq!(square.id, SourceOutline::square().expect("square").id);
    }

    #[test]
    fn the_scale_comes_before_the_offset_and_the_pen() {
        let placed = PlacedOutline {
            outline: SourceOutline::square().expect("square"),
            place: GlyphPlace {
                scale: (0.5, 0.25),
                offset: (-2.0, -20.0),
                pen: Point::from_xy(100.0, 10.0),
                ascent: 0.0,
            },
        };
        let bounds = placed.path().expect("path").bounds();
        assert_eq!(placed.columns(), (98.0, 130.0));
        assert_eq!((bounds.left(), bounds.right()), placed.columns());
        assert_eq!((bounds.top(), bounds.bottom()), (-10.0, 6.0));
    }
}
