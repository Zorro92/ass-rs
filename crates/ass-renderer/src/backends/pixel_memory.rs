//! Memory for large bitmaps that is used again.
//!
//! Systems hand out large blocks as new pages and clear each of them when it is
//! first written to. On small processors that takes longer than to draw what is
//! in them, so the memory of bitmaps that nobody has any more is kept for the
//! next ones.

use std::sync::Arc;

/// Blocks of up to this many bytes are left to the allocator, which keeps them.
pub(crate) const SMALL: usize = 1 << 16;

/// Memory is given back if it isn't used for this many frames.
const KEPT_FRAMES: u8 = 4;

/// Frames without new bitmaps until the shared ones are looked at anyway.
const QUIET_FRAMES: u8 = 16;

/// Large bitmaps that were made and the memory of those that are gone.
#[derive(Default)]
pub(crate) struct PixelMemory {
    /// Bitmaps that somebody had when they were last looked at.
    shared: Vec<Arc<Vec<u8>>>,
    /// Memory to use again and for how many frames it was not.
    free: Vec<(Vec<u8>, u8)>,
    /// The frames since something was last shared.
    quiet_frames: u8,
}

impl PixelMemory {
    /// Memory for `count` pixels, without any of them.
    pub(crate) fn empty(&mut self, count: usize) -> Vec<u8> {
        if count <= SMALL {
            return Vec::with_capacity(count);
        }
        let Some(mut pixels) = self.find(count) else {
            return Vec::with_capacity(rounded(count));
        };
        pixels.clear();
        pixels
    }

    /// `count` pixels without coverage.
    pub(crate) fn zeroed(&mut self, count: usize) -> Vec<u8> {
        if count <= SMALL {
            return vec![0; count];
        }
        let Some(mut pixels) = self.find(count) else {
            let mut pixels = vec![0; rounded(count)];
            pixels.truncate(count);
            return pixels;
        };
        pixels.clear();
        pixels.resize(count, 0);
        pixels
    }

    /// Share `pixels` and use their memory again once nobody else has them.
    pub(crate) fn share(&mut self, pixels: Vec<u8>) -> Arc<Vec<u8>> {
        let is_large = pixels.capacity() > SMALL;
        let pixels = Arc::new(pixels);
        if is_large {
            self.shared.push(Arc::clone(&pixels));
            self.quiet_frames = 0;
        }
        pixels
    }

    /// Get ready for the next frame: see which bitmaps are gone, and give back
    /// what was not used for a while.
    pub(crate) fn next_frame(&mut self) {
        self.free.retain_mut(|(_, frames)| {
            *frames += 1;
            *frames <= KEPT_FRAMES
        });
        if self.quiet_frames == 0 || self.quiet_frames == QUIET_FRAMES {
            self.collect();
            self.quiet_frames = 0;
        }
        self.quiet_frames += 1;
    }

    /// Keep no more unused memory than `max_bytes`.
    pub(crate) fn limit(&mut self, max_bytes: usize) {
        self.collect();
        let mut bytes = 0;
        self.free.retain(|(pixels, _)| {
            bytes += pixels.capacity();
            bytes <= max_bytes
        });
    }

    /// The bytes of the memory that waits to be used again.
    pub(crate) fn kept_bytes(&self) -> usize {
        let pixels = self.free.iter().map(|(pixels, _)| pixels.capacity());
        pixels.sum::<usize>() + self.shared.capacity() * size_of::<Arc<Vec<u8>>>()
    }

    /// The smallest memory that `count` pixels fit in without much left over.
    fn find(&mut self, count: usize) -> Option<Vec<u8>> {
        self.find_free(count).or_else(|| {
            self.collect();
            self.find_free(count)
        })
    }

    fn find_free(&mut self, count: usize) -> Option<Vec<u8>> {
        let sizes = self.free.iter().map(|(pixels, _)| pixels.capacity());
        let fits = sizes
            .enumerate()
            .filter(|(_, size)| (count..=count + count / 4).contains(size));
        let (at, _) = fits.min_by_key(|(_, size)| *size)?;
        Some(self.free.swap_remove(at).0)
    }

    /// Take the memory of the bitmaps that nobody else has.
    fn collect(&mut self) {
        let free = &mut self.free;
        self.shared.retain_mut(|pixels| {
            if Arc::strong_count(pixels) > 1 {
                return true;
            }
            let Some(pixels) = Arc::get_mut(pixels) else {
                return true;
            };
            free.push((core::mem::take(pixels), 0));
            false
        });
    }
}

/// The memory to ask for, so that it also fits bitmaps that are a little larger.
const fn rounded(count: usize) -> usize {
    count.next_multiple_of(count.next_power_of_two() / 16)
}

#[cfg(test)]
mod tests;
