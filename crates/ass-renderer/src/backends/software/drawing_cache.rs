//! Cached coverage of `\p` drawings without a border.
//!
//! Such a drawing is one coverage mask in one colour, so its mask (blurred
//! once when the drawing has `\blur`) is cached by its shape and blur and is
//! coloured, clipped and composited each frame, as libass caches a drawing's
//! bitmap apart from its colour. A fade or colour change then costs a
//! composite, and a miss blurs one channel instead of four. Bordered drawings
//! keep the vector path in [`super::vector`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use tiny_skia::{Path, PathSegment, Point, Transform};

use crate::backends::blur::gaussian_blur_channels;
use crate::backends::coverage::clip::{clip_bitmap, ClipRect};
use crate::backends::coverage::{composite_bitmap, CoverageTile, RenderBitmap};
use crate::pipeline::VectorData;

use super::cache::EMIT_SINK;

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

/// A drawing's coverage and the offset of its top-left pixel from the pixel
/// its bounds start in.
struct DrawingMask {
    tile: CoverageTile,
    offset: (i32, i32),
}

std::thread_local! {
    static DRAWING_MASKS: RefCell<HashMap<DrawingKey, Rc<DrawingMask>>> =
        RefCell::new(HashMap::new());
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

/// libass's `blur_radius_scale`, `2 / sqrt(ln 256)`: maps a `\blur` radius in
/// screen pixels to the Gaussian's standard deviation.
fn blur_radius_scale() -> f32 {
    2.0 / 256.0_f32.ln().sqrt()
}

/// Rasterize `local` and blur it by `blur` pixels, with a margin of three
/// radii for the blur to spread into.
fn rasterize_mask(local: &Path, blur: f32) -> Option<DrawingMask> {
    let (tile, x, y) = CoverageTile::rasterize(local)?;
    if blur <= 0.0 {
        return Some(DrawingMask {
            tile,
            offset: (x, y),
        });
    }
    let pad = (blur * 3.0).ceil().max(1.0) as usize;
    let (width, height) = (
        tile.width as usize + 2 * pad,
        tile.height as usize + 2 * pad,
    );
    let mut data = vec![0; width * height];
    for (row, source) in data
        .chunks_exact_mut(width)
        .skip(pad)
        .zip(tile.data.chunks_exact(tile.width as usize))
    {
        row[pad..pad + source.len()].copy_from_slice(source);
    }
    gaussian_blur_channels(&mut data, width, height, 1, blur * blur_radius_scale());
    let pad = i32::try_from(pad).ok()?;
    Some(DrawingMask {
        tile: CoverageTile {
            width: u32::try_from(width).ok()?,
            height: u32::try_from(height).ok()?,
            data: Arc::new(data),
        },
        offset: (x - pad, y - pad),
    })
}

/// The cached mask of `local` blurred by `blur`, rasterized now on a miss.
fn drawing_mask(local: &Path, blur: f32) -> Option<Rc<DrawingMask>> {
    let key = DrawingKey::new(local, blur);
    if let Some(mask) = DRAWING_MASKS.with(|cache| cache.borrow().get(&key).cloned()) {
        return Some(mask);
    }
    let mask = Rc::new(rasterize_mask(local, blur)?);
    DRAWING_MASKS.with(|cache| {
        let mut map = cache.borrow_mut();
        if map.len() >= MAX_ENTRIES {
            map.clear();
        }
        map.insert(key, Rc::clone(&mask));
    });
    Some(mask)
}

impl super::SoftwareBackend {
    /// Draw a borderless drawing from its cached mask, in its colour and
    /// cropped to its clip like libass. Returns `false` for a bordered drawing,
    /// which the caller draws on the vector path.
    pub(super) fn draw_cached_drawing(&mut self, data: &VectorData, path: &Path) -> bool {
        if data.stroke.is_some() {
            return false;
        }
        let bounds = path.bounds();
        let origin = (bounds.left().floor() as i32, bounds.top().floor() as i32);
        let shift = Transform::from_translate(-origin.0 as f32, -origin.1 as f32);
        let Some(mask) = path
            .clone()
            .transform(shift)
            .and_then(|local| drawing_mask(&local, data.blur))
        else {
            return true;
        };
        let bitmap = RenderBitmap::Coverage {
            width: mask.tile.width,
            height: mask.tile.height,
            coverage: Arc::clone(&mask.tile.data),
            x: origin.0 + mask.offset.0,
            y: origin.1 + mask.offset.1,
            color: data.color,
        };
        let frame = (self.pixmap.width(), self.pixmap.height());
        let bitmaps = match data.clip {
            Some((x1, y1, x2, y2, inverse)) => clip_bitmap(
                bitmap,
                &ClipRect::from_corners(x1, y1, x2, y2, inverse),
                frame,
            ),
            None => vec![bitmap],
        };
        EMIT_SINK.with(|sink| match sink.borrow_mut().as_mut() {
            Some(list) => list.extend(bitmaps),
            None => {
                for bitmap in &bitmaps {
                    composite_bitmap(self.pixmap.data_mut(), frame.0, frame.1, bitmap);
                }
            }
        });
        true
    }
}
