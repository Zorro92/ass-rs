//! Cached coverage of `\p` drawings without a border.
//!
//! Such a drawing is one coverage mask in one colour, so its mask (blurred
//! once when the drawing has `\blur`) is cached by its shape and blur and is
//! coloured, clipped and composited each frame, as libass caches a drawing's
//! bitmap apart from its colour. A fade or colour change then costs a
//! composite, and a miss blurs one channel instead of four. Bordered drawings
//! are drawn in [`super::vector`].

use tiny_skia::{Path, PathSegment, Point, Transform};

use crate::backends::blur::blur_tile;
use crate::backends::cascade_blur::BlurMemory;
use crate::backends::coverage::{ops::Positioned, CoverageTile, RenderBitmap};
use crate::backends::pixel_memory::PixelMemory;
use crate::pipeline::VectorData;
use crate::utils::LimitedCache;

/// The memory that the masks may take: one can be as large as the frame.
const MAX_BYTES: usize = 64 << 20;

/// A drawing's shape, moved so its bounds start in the pixel at the origin,
/// and its blur radius, as bits.
#[derive(Clone, PartialEq, Eq, Hash)]
struct DrawingKey {
    verbs: Vec<u8>,
    points: Vec<(u32, u32)>,
    blur: u32,
}

/// The masks of the drawings drawn last, placed from the pixel their bounds
/// start in.
pub(super) struct DrawingMasks(LimitedCache<DrawingKey, Positioned>);

impl Default for DrawingMasks {
    fn default() -> Self {
        Self(LimitedCache::new(MAX_BYTES))
    }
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

    /// The memory that the key takes, in bytes.
    fn size(&self) -> usize {
        size_of::<Self>() + self.verbs.len() + size_of_val(self.points.as_slice())
    }
}

impl DrawingMasks {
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

    /// The mask of `local` blurred by `blur`, rasterized now on a miss.
    fn mask(&mut self, local: &Path, blur: f32) -> Option<Positioned> {
        let key = DrawingKey::new(local, blur);
        if let Some(mask) = self.0.get(&key) {
            return Some(mask.clone());
        }
        let tile = CoverageTile::rasterize(local)?;
        let radius = (blur.into(), blur.into());
        let (blurs, memory) = (&mut BlurMemory::default(), &mut PixelMemory::default());
        let mask = blur_tile(tile, radius, 0, blurs, memory);
        let size = key.size() + mask.0.data.len();
        self.0.store(key, mask.clone(), size);
        Some(mask)
    }
}

/// The bitmap of a borderless drawing with the outline `path`: its mask, one of
/// the `kept` if it can be, in its colour.
pub(super) fn cached_drawing(
    path: &Path,
    data: &VectorData,
    kept: &mut DrawingMasks,
) -> Option<RenderBitmap> {
    let bounds = path.bounds();
    let origin = (bounds.left().floor() as i32, bounds.top().floor() as i32);
    let shift = Transform::from_translate(-origin.0 as f32, -origin.1 as f32);
    let (tile, x, y) = kept.mask(&path.clone().transform(shift)?, data.blur)?;
    Some(RenderBitmap::Coverage {
        width: tile.width,
        height: tile.height,
        coverage: tile.data,
        x: origin.0 + x,
        y: origin.1 + y,
        color: data.color,
    })
}
