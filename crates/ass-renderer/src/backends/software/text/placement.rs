//! Where a run's glyphs go around its anchor, the pen's start on the baseline:
//! they are stretched by `\fscx`, which is where the border grows, sheared by
//! `\fax`/`\fay` one by one, each around its own origin, and then turned
//! together by `\frz` as an affine transform and by `\frx` and `\fry` as a
//! projection. The picture this makes is stretched sideways last, if the
//! frame's pixels are not square.
//!
//! As in libass (`quantize_transform`), the middle of the run's first glyph is
//! moved to the nearest eighth of a pixel on the screen, and the other glyphs
//! are whole eighths away from it. So of the place on the screen only the part
//! of a pixel counts, and a run that moves comes back to the same placements.

use tiny_skia::{Path, Point, Transform};

use crate::pipeline::shaping::{PlacedOutline, ShapedText};

use super::effects::{Rotation, RunEffects};
use super::eighths::{nearest_eighth, split_pixel, way_to_eighth, FirstGlyph};
use super::tilt::Tilt;

/// How far from its middle the edges of a glyph can lie for libass to draw it,
/// in pixels (`quantize_transform`).
pub(super) const REACH: f32 = 125_000.0;

/// How far from the run's pixel a glyph is drawn: beyond this, coordinates
/// no longer tell one pixel from the next. libass draws nothing at 125,000
/// pixels from the frame's corner, where no glyph within `REACH` shows.
const FARTHEST: f32 = 16_777_216.0;

/// The least area that a square pixel of a run covers on the screen for its
/// glyphs to be moved to whole eighths: a run seen edge-on has no place to
/// move them to.
const LEAST_AREA: f32 = 0.01;

/// The way from a run's shaped glyphs to their shapes around the pixel that
/// the anchor lies in.
#[derive(Clone, Copy)]
pub(super) struct Placement {
    /// The pixel.
    pub(super) pixel: (i32, i32),
    /// The way from the pixel to the anchor, less than a pixel each way.
    part: (f32, f32),
    /// How much wider the glyphs are drawn, before the rest.
    stretch: f32,
    /// The shear of the stretched glyphs.
    shear: Transform,
    /// The turn about the anchor in the plane of the picture. Without a tilt
    /// it stretches the picture to the frame's pixels too.
    flat: Transform,
    tilt: Option<Tilt>,
    first: FirstGlyph,
}

/// A [`Placement`] without its pixel, as bits.
pub(super) type PlacementKey = ([u32; 11], Option<[u32; 6]>);

impl Placement {
    /// The placement of a run with its anchor at `anchor`, whose `first` glyph
    /// is this one, in a frame whose pixels are `aspect` times as wide as high.
    /// A rotation without an origin turns the run about its own middle.
    pub(super) fn new(
        run: &RunEffects,
        shaped: &ShapedText,
        anchor: (f32, f32),
        aspect: f32,
        first: Option<&PlacedOutline>,
    ) -> Self {
        let stretch = run.stretch;
        let (fax, fay) = run.shear;
        let mut placement = Self {
            pixel: (0, 0),
            part: (0.0, 0.0),
            stretch,
            shear: if stretch == 0.0 {
                Transform::identity()
            } else {
                Transform::from_row(1.0, fay / stretch, fax * stretch, 1.0, 0.0, 0.0)
            },
            flat: Transform::identity(),
            tilt: None,
            first: first.map_or_else(FirstGlyph::default, FirstGlyph::new),
        };
        if let Some(Rotation {
            x,
            y,
            z,
            origin,
            camera,
        }) = run.rotation
        {
            let centre = origin.map_or(
                (shaped.width / 2.0, shaped.height / 2.0 - shaped.baseline),
                |(x, y)| (x - anchor.0, y - anchor.1),
            );
            if z != 0.0 {
                placement.flat = Transform::from_rotate_at(-z, centre.0, centre.1);
            }
            placement.tilt = Tilt::new((x, y), centre, camera, aspect);
        }
        if placement.tilt.is_none() {
            placement.flat = placement.flat.post_scale(aspect, 1.0);
        }
        placement.move_to((anchor.0 * aspect, anchor.1));
        placement
    }

    /// Put the anchor at `anchor` on the screen, or next to it for the first glyph to be at
    /// a whole eighth of a pixel.
    fn move_to(&mut self, anchor: (f32, f32)) {
        let FirstGlyph { pen, middle, .. } = self.first;
        let first = self.on_screen(self.sheared_point(pen, middle));
        let eighths = (
            nearest_eighth(anchor.0, first.x),
            nearest_eighth(anchor.1, first.y),
        );
        let (column, right) = split_pixel(eighths.0, first.x);
        let (row, down) = split_pixel(eighths.1, first.y);
        self.pixel = (column, row);
        self.part = (right, down);
        self.first.eighths = (eighths.0 & 7, eighths.1 & 7);
    }

    fn stretched_point(&self, point: Point) -> Point {
        Point::from_xy(point.x * self.stretch, point.y)
    }

    /// Where a point `from_pen` of a glyph is in the run once it is stretched
    /// and sheared.
    fn sheared_point(&self, pen: Point, from_pen: Point) -> Point {
        let mut from_pen = self.stretched_point(from_pen);
        self.shear.map_point(&mut from_pen);
        self.stretched_point(pen) + from_pen
    }

    /// Where a point of the sheared run is on the screen, from the anchor.
    fn on_screen(&self, point: Point) -> Point {
        let flat = self.turned_flat(point);
        self.tilt.as_ref().map_or(flat, |tilt| tilt.point(flat))
    }

    fn turned_flat(&self, mut point: Point) -> Point {
        self.flat.map_point(&mut point);
        point
    }

    /// The run's `glyphs` with the width they are drawn with, each where it is
    /// before the run is turned, but not sheared yet. Glyphs beyond libass's limits are left out.
    pub(super) fn stretched(&self, glyphs: &[PlacedOutline]) -> Vec<PlacedOutline> {
        let widen = Transform::from_scale(self.stretch, 1.0);
        let stretched = |glyph: &PlacedOutline| {
            let middle = self.sheared_point(glyph.pen, glyph.middle());
            if self.stretch == 0.0 || !self.is_within_limits(&glyph.path, middle) {
                return None;
            }
            Some(PlacedOutline {
                path: glyph.path.clone().transform(widen)?,
                pen: self.stretched_point(glyph.pen) + self.nudge(glyph, middle),
            })
        };
        glyphs.iter().filter_map(stretched).collect()
    }

    /// How far to move `glyph`, whose middle is `middle`, before the run is
    /// turned for it to be whole eighths of a pixel from the first glyph on
    /// the screen.
    fn nudge(&self, glyph: &PlacedOutline, middle: Point) -> Point {
        let along = |step: Point| -> Point {
            match &self.tilt {
                Some(_) => self.on_screen(middle + step) - self.on_screen(middle),
                None => self.turned_flat(step) - self.turned_flat(Point::zero()),
            }
        };
        let right = along(Point::from_xy(1.0, 0.0));
        let down = along(Point::from_xy(0.0, 1.0));
        let from_first = match &self.tilt {
            Some(_) => {
                let first = self.sheared_point(self.first.pen, self.first.middle);
                self.on_screen(middle) - self.on_screen(first)
            }
            None => {
                let pens = glyph.pen - self.first.pen;
                let way = self.sheared_point(pens, glyph.middle() - self.first.middle);
                self.turned_flat(way) - self.turned_flat(Point::zero())
            }
        };
        let x = way_to_eighth(from_first.x, self.first.eighths.0);
        let y = way_to_eighth(from_first.y, self.first.eighths.1);
        let area = right.x * down.y - down.x * right.y;
        if area.abs() < LEAST_AREA {
            return Point::zero();
        }
        Point::from_xy(
            (x * down.y - y * down.x) / area,
            (y * right.x - x * right.y) / area,
        )
    }

    /// Whether libass draws a glyph with `outline`, whose middle is `centre`,
    /// at this size. The place on the screen does not count, as masks are kept
    /// without it.
    fn is_within_limits(&self, outline: &Path, centre: Point) -> bool {
        let centre = self.turned_flat(centre);
        let seen = match &self.tilt {
            Some(tilt) => tilt.in_view(centre),
            None => Some(centre),
        };
        let is_near = |Point { x, y }| x.abs().max(y.abs()) < FARTHEST;
        let bounds = outline.bounds();
        let across = bounds.width() / 2.0 * self.stretch + 1.0;
        let down = bounds.height() / 2.0 + 1.0;
        let Transform { sx, ky, kx, sy, .. } = self.shear.post_concat(self.flat);
        let is_small = [sx * across, ky * across, kx * down, sy * down]
            .iter()
            .all(|side| side.abs() < REACH);
        is_small && seen.is_some_and(is_near)
    }

    /// One of the stretched glyphs, or its border, sheared.
    pub(super) fn sheared(&self, glyph: PlacedOutline) -> Option<PlacedOutline> {
        Some(PlacedOutline {
            path: glyph.path.transform(self.shear)?,
            pen: glyph.pen,
        })
    }

    /// The outline of the sheared glyphs, or of their borders, around the
    /// pixel.
    pub(super) fn turned(&self, outline: Path) -> Option<Path> {
        let (right, down) = self.part;
        match &self.tilt {
            Some(tilt) => tilt
                .path(&outline.transform(self.flat)?)?
                .transform(Transform::from_translate(right, down)),
            None => outline.transform(self.flat.post_translate(right, down)),
        }
    }

    /// The bits of everything the outlines depend on, for a cache key.
    pub(super) fn key(&self) -> PlacementKey {
        let Transform {
            sx,
            kx,
            ky,
            sy,
            tx,
            ty,
        } = self.flat;
        let (right, down) = self.part;
        let (fax, fay) = (self.shear.kx, self.shear.ky);
        let place = [self.stretch, fax, fay, sx, kx, ky, sy, tx, ty, right, down];
        (place.map(f32::to_bits), self.tilt.as_ref().map(Tilt::key))
    }
}
