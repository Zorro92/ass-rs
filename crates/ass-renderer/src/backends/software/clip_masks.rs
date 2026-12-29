//! Rasterized `\clip`/`\iclip` drawings, kept between layers and frames as
//! libass keeps them in its bitmap cache.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::backends::coverage::clip::ShapeMask;
use crate::pipeline::drawing::ClipShape;

use super::mask_cache::MaskCache;

/// The memory that the masks may take: one can be as large as the frame.
const MAX_BYTES: usize = 64 << 20;

/// An outline's key and the size of the frame it is rasterized for.
type MaskKey = (Arc<[u32]>, (u32, u32));

std::thread_local! {
    static CLIP_MASKS: RefCell<MaskCache<MaskKey, ShapeMask>> =
        RefCell::new(MaskCache::new(MAX_BYTES));
}

/// The mask of `shape` in a `frame`-sized picture, rasterized now unless it is
/// cached.
pub(super) fn clip_mask(shape: &ClipShape, frame: (u32, u32)) -> Rc<ShapeMask> {
    CLIP_MASKS.with(|cache| {
        let mut cache = cache.borrow_mut();
        let key = (Arc::clone(&shape.key), frame);
        if let Some(mask) = cache.get(&key) {
            return mask;
        }
        let mask = Rc::new(ShapeMask::new(shape.path.as_ref(), frame));
        let size = mask.size() + size_of_val(&*shape.key);
        cache.store(key, Rc::clone(&mask), size);
        mask
    })
}

#[cfg(test)]
mod tests {
    use super::{clip_mask, ClipShape};
    use crate::pipeline::outline::SourceOutline;
    use std::rc::Rc;

    fn square(size: f32) -> ClipShape {
        let rect = tiny_skia::Rect::from_xywh(0.0, 0.0, size, size).expect("square");
        let outline = SourceOutline::new(&tiny_skia::PathBuilder::from_rect(rect));
        ClipShape::new(outline.as_ref(), 1, (64.0, 64.0), false)
    }

    #[test]
    fn a_mask_is_rasterized_once_for_each_shape_and_frame() {
        let first = clip_mask(&square(8.0), (20, 20));
        assert!(Rc::ptr_eq(&first, &clip_mask(&square(8.0), (20, 20))));
        assert!(!Rc::ptr_eq(&first, &clip_mask(&square(8.0), (5, 5))));
        assert!(!Rc::ptr_eq(&first, &clip_mask(&square(9.0), (20, 20))));
    }
}
