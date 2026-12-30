//! Cached coverage of `\p` drawings without a border.
//!
//! Such a drawing is one coverage mask in one colour, so its mask (blurred
//! once when the drawing has `\blur`) is cached by its shape and blur and is
//! coloured, clipped and composited each frame, as libass caches a drawing's
//! bitmap apart from its colour. A fade or colour change then costs a
//! composite, and a miss blurs one channel instead of four. Bordered drawings
//! are drawn in [`super::vector`].

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use ahash::AHashMap;
use tiny_skia::{Path, PathSegment, Point, Transform};

use crate::backends::blur::blur_tile;
use crate::backends::coverage::{ops::Positioned, CoverageTile, RenderBitmap};
use crate::pipeline::VectorData;

/// Masks kept before the cache is dropped wholesale, to bound its memory.
const MAX_ENTRIES: usize = 128;

/// A drawing's shape, moved so its bounds start in the pixel at the origin,
/// and its blur radius, as bits.
#[derive(Clone, PartialEq, Eq, Hash)]
struct DrawingKey {
    verbs: Vec<u8>,
    points: Vec<(u32, u32)>,
    blur: u32,
}

std::thread_local! {
    /// Each drawing's coverage, placed from the pixel its bounds start in.
    static DRAWING_MASKS: RefCell<AHashMap<DrawingKey, Rc<Positioned>>> =
        RefCell::new(AHashMap::new());
}

impl DrawingKey {
    fn new(local: &Path, blur: f32) -> Self {
        let mut verbs = Vec::new();
        let mut points = Vec::new();
        let mut push = |verb: u8, segment_points: &[Point]| {
            verbs.push(verb);
            points.extend(
                segment_points
                    .iter()
                    .map(|p| (p.x.to_bits(), p.y.to_bits())),
            );
        };
        for segment in local.segments() {
            match segment {
                PathSegment::MoveTo(p) => push(0, &[p]),
                PathSegment::LineTo(p) => push(1, &[p]),
                PathSegment::QuadTo(c, p) => push(2, &[c, p]),
                PathSegment::CubicTo(c1, c2, p) => push(3, &[c1, c2, p]),
                PathSegment::Close => push(4, &[]),
            }
        }
        Self {
            verbs,
            points,
            blur: blur.to_bits(),
        }
    }
}

/// The cached mask of `local` blurred by `blur`, rasterized now on a miss.
fn drawing_mask(local: &Path, blur: f32) -> Option<Rc<Positioned>> {
    let key = DrawingKey::new(local, blur);
    if let Some(mask) = DRAWING_MASKS.with(|cache| cache.borrow().get(&key).cloned()) {
        return Some(mask);
    }
    let mask = Rc::new(blur_tile(
        CoverageTile::rasterize(local)?,
        (blur.into(), blur.into()),
    ));
    DRAWING_MASKS.with(|cache| {
        let mut map = cache.borrow_mut();
        if map.len() >= MAX_ENTRIES {
            map.clear();
        }
        map.insert(key, Rc::clone(&mask));
    });
    Some(mask)
}

/// The bitmap of a borderless drawing with the outline `path`, from its cached
/// mask in its colour.
pub(super) fn cached_drawing(path: &Path, data: &VectorData) -> Option<RenderBitmap> {
    let bounds = path.bounds();
    let origin = (bounds.left().floor() as i32, bounds.top().floor() as i32);
    let shift = Transform::from_translate(-origin.0 as f32, -origin.1 as f32);
    let mask = drawing_mask(&path.clone().transform(shift)?, data.blur)?;
    let (tile, x, y) = &*mask;
    Some(RenderBitmap::Coverage {
        width: tile.width,
        height: tile.height,
        coverage: Arc::clone(&tile.data),
        x: origin.0 + x,
        y: origin.1 + y,
        color: data.color,
    })
}
