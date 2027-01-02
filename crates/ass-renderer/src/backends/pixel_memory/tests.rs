use std::sync::Arc;

use super::{rounded, PixelMemory, KEPT_FRAMES, QUIET_FRAMES, SMALL};

const LARGE: usize = 3 * SMALL;

#[test]
fn memory_is_used_again_once_nobody_has_the_bitmap() {
    let mut memory = PixelMemory::default();
    let mut pixels = memory.zeroed(LARGE);
    pixels.fill(7);
    let place = pixels.as_ptr();
    let shared = memory.share(pixels);
    let other = memory.zeroed(LARGE);
    assert_ne!(other.as_ptr(), place);
    assert!(shared.iter().all(|&pixel| pixel == 7));
    drop(shared);
    let again = memory.zeroed(LARGE - 100);
    assert_eq!(again.as_ptr(), place);
    assert!(again.len() == LARGE - 100 && again.iter().all(|&pixel| pixel == 0));
    let _ = memory.share(again);
    let empty = memory.empty(LARGE);
    assert!(empty.as_ptr() == place && empty.is_empty());
}

#[test]
fn a_bitmap_that_grows_a_little_fits_where_it_was() {
    let mut memory = PixelMemory::default();
    let count = 10 * SMALL + 1;
    let pixels = memory.empty(count);
    let place = pixels.as_ptr();
    drop(memory.share(pixels));
    let larger = rounded(count);
    assert!((count + 1..=count + count / 8).contains(&larger));
    let again = memory.empty(larger);
    assert_eq!(again.as_ptr(), place);
}

#[test]
fn memory_with_much_room_left_is_not_used() {
    let mut memory = PixelMemory::default();
    let pixels = memory.empty(8 * SMALL);
    drop(memory.share(pixels));
    assert!(memory.empty(4 * SMALL).capacity() < 5 * SMALL);
    assert_eq!(memory.free.len(), 1);
    assert!(memory.empty(8 * SMALL + 1).capacity() > 8 * SMALL);
    assert_eq!(memory.free.len(), 1);
}

#[test]
fn small_bitmaps_are_left_to_the_allocator() {
    let mut memory = PixelMemory::default();
    for pixels in [memory.zeroed(SMALL), memory.empty(SMALL)] {
        assert_eq!(pixels.capacity(), SMALL);
        let pixels = memory.share(pixels);
        assert_eq!(Arc::strong_count(&pixels), 1);
    }
    assert_eq!(memory.kept_bytes(), 0);
}

#[test]
fn unused_memory_is_given_back_after_some_frames() {
    let mut memory = PixelMemory::default();
    let pixels = memory.zeroed(LARGE);
    let shared = memory.share(pixels);
    for _ in 0..3 {
        memory.next_frame();
    }
    drop(shared);
    for _ in 3..QUIET_FRAMES {
        memory.next_frame();
        assert_eq!(memory.shared.len(), 1);
    }
    memory.next_frame();
    assert!(memory.shared.is_empty() && memory.kept_bytes() >= LARGE);
    for _ in 0..KEPT_FRAMES {
        assert_eq!(memory.free.len(), 1);
        memory.next_frame();
    }
    memory.next_frame();
    assert!(memory.free.is_empty());
}

#[test]
fn only_as_much_unused_memory_as_allowed_is_kept() {
    let mut memory = PixelMemory::default();
    let bitmaps = [0; 3].map(|_| {
        let pixels = memory.zeroed(LARGE);
        memory.share(pixels)
    });
    let [first, ..] = &bitmaps;
    let first = Arc::clone(first);
    drop(bitmaps);
    memory.limit(LARGE + LARGE / 2);
    assert_eq!((memory.free.len(), memory.shared.len()), (1, 1));
    drop(first);
    memory.limit(0);
    assert!(memory.free.is_empty() && memory.shared.is_empty());
}
