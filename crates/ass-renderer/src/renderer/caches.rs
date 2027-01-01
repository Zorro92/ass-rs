//! The memory that a renderer takes for what it keeps between frames.

use super::Renderer;
use crate::cache::{CacheLimits, CacheUsage};
use crate::pipeline::font_set::FontSet;
use crate::utils::after_trimming;

impl Renderer {
    /// Take no more memory than `limits` from now on for what is kept between
    /// frames. If more is taken now, all of it is dropped.
    ///
    /// What is kept for fonts belongs to those of the context: renderers with
    /// copies of one context share it.
    pub fn set_cache_limits(&mut self, limits: CacheLimits) {
        self.cache_limits = limits;
        if self.mask_bytes() > limits.masks {
            self.frame_cache.clear();
            self.drop_oldest_masks(0.0);
            self.drop_oldest_masks(0.0);
        }
        if self.fonts().kept_bytes() > limits.fonts {
            self.fonts().drop_oldest(0.0);
            self.fonts().drop_oldest(0.0);
        }
    }

    /// The memory that is taken by what is kept between frames.
    pub fn cache_usage(&self) -> CacheUsage {
        CacheUsage {
            masks: self.mask_bytes(),
            fonts: self.fonts().kept_bytes(),
        }
    }

    /// Drop what was used longest ago if more is kept than the limits allow.
    pub(super) fn trim_caches(&mut self) {
        if let Some(share) = share_within(self.cache_limits.masks, self.mask_bytes()) {
            self.drop_oldest_masks(share);
        }
        let fonts = self.fonts();
        if let Some(share) = share_within(self.cache_limits.fonts, fonts.kept_bytes()) {
            fonts.drop_oldest(share);
        }
    }

    fn mask_bytes(&self) -> usize {
        self.backend.kept_bytes() + self.pipeline.kept_bytes()
    }

    fn drop_oldest_masks(&mut self, share: f64) {
        self.backend.drop_oldest(share);
        self.pipeline.drop_oldest(share);
    }

    /// The fonts that the last script was drawn with.
    fn fonts(&self) -> &FontSet {
        let of_script = self.script_fonts.last();
        of_script.unwrap_or_else(|| self.context.fonts())
    }
}

/// The share of `bytes` that is left when they are trimmed to `max_bytes`, or
/// `None` if they are within it.
fn share_within(max_bytes: usize, bytes: usize) -> Option<f64> {
    (bytes > max_bytes).then(|| after_trimming(max_bytes) as f64 / bytes as f64)
}
