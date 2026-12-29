//! Rasterized `\clip`/`\iclip` drawings, kept between layers and frames as
//! libass keeps them in its bitmap cache.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::backends::coverage::clip::ShapeMask;
use crate::pipeline::drawing::ClipShape;

/// Mask memory kept before the cache is dropped wholesale: a mask can be as
/// large as the frame.
const MAX_BYTES: usize = 32 << 20;

/// An outline's key and the size of the frame it is rasterized for.
type MaskKey = (Arc<[u32]>, (u32, u32));

#[derive(Default)]
struct ClipMasks {
    masks: HashMap<MaskKey, Rc<ShapeMask>>,
    bytes: usize,
}

std::thread_local! {
    static CLIP_MASKS: RefCell<ClipMasks> = RefCell::default();
}

impl ClipMasks {
    /// Keep `mask` for `key`, dropping all others first when they would take
    /// more than `max_bytes` together.
    fn store(&mut self, key: MaskKey, mask: Rc<ShapeMask>, max_bytes: usize) {
        if self.bytes + mask.size() > max_bytes {
            *self = Self::default();
        }
        self.bytes += mask.size();
        self.masks.insert(key, mask);
    }
}

/// The mask of `shape` in a `frame`-sized picture, rasterized now unless it is
/// cached.
pub(super) fn clip_mask(shape: &ClipShape, frame: (u32, u32)) -> Rc<ShapeMask> {
    CLIP_MASKS.with(|cache| {
        let mut cache = cache.borrow_mut();
        let key = (Arc::clone(&shape.key), frame);
        if let Some(mask) = cache.masks.get(&key) {
            return Rc::clone(mask);
        }
        let mask = Rc::new(ShapeMask::new(shape.path.as_ref(), frame));
        cache.store(key, Rc::clone(&mask), MAX_BYTES);
        mask
    })
}

#[cfg(test)]
mod tests {
    use super::{clip_mask, ClipMasks, ClipShape, ShapeMask};
    use std::rc::Rc;

    fn square(size: f32) -> ClipShape {
        let rect = tiny_skia::Rect::from_xywh(0.0, 0.0, size, size).expect("square");
        let outline = tiny_skia::PathBuilder::from_rect(rect);
        ClipShape::new(Some(outline), 1, (1.0, 1.0), false)
    }

    #[test]
    fn a_mask_is_rasterized_once_for_each_shape_and_frame() {
        let first = clip_mask(&square(8.0), (20, 20));
        assert!(Rc::ptr_eq(&first, &clip_mask(&square(8.0), (20, 20))));
        assert!(!Rc::ptr_eq(&first, &clip_mask(&square(8.0), (5, 5))));
        assert!(!Rc::ptr_eq(&first, &clip_mask(&square(9.0), (20, 20))));
    }

    #[test]
    fn the_cache_stays_within_its_memory_limit() {
        let mut cache = ClipMasks::default();
        let mut kept = Vec::new();
        for size in [4.0, 5.0, 7.0, 3.0] {
            let shape = square(size);
            let mask = Rc::new(ShapeMask::new(shape.path.as_ref(), (20, 20)));
            cache.store((shape.key, (20, 20)), mask, 50);
            kept.push((cache.masks.len(), cache.bytes));
        }
        assert_eq!(kept, [(1, 16), (2, 41), (1, 49), (1, 9)]);
    }
}
