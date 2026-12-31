//! The memory that a renderer takes for what it keeps between frames.

use super::Renderer;
use crate::cache::{CacheLimits, CacheUsage, KeptBytes};
use crate::pipeline::font_set::FontSet;

impl Renderer {
    /// Take no more memory than `limits` from now on for what is kept between
    /// frames. If more is taken now, all of it is dropped.
    ///
    /// What is kept for fonts belongs to those of the context: renderers with
    /// copies of one context share it.
    pub fn set_cache_limits(&mut self, limits: CacheLimits) {
        self.cache_limits = limits;
        if self.mask_bytes().all > limits.masks {
            self.frame_cache.clear();
            self.drop_unused_masks();
            self.drop_unused_masks();
        }
        if self.fonts().kept_bytes().all > limits.fonts {
            self.fonts().drop_unused();
            self.fonts().drop_unused();
        }
    }

    /// The memory that is taken by what is kept between frames.
    pub fn cache_usage(&self) -> CacheUsage {
        CacheUsage {
            masks: self.mask_bytes().all,
            fonts: self.fonts().kept_bytes().all,
        }
    }

    /// Drop what was not used lately if more is kept than the limits allow.
    pub(super) fn trim_caches(&mut self) {
        if self.mask_bytes().is_beyond(self.cache_limits.masks) {
            self.drop_unused_masks();
        }
        let fonts = self.fonts();
        if fonts.kept_bytes().is_beyond(self.cache_limits.fonts) {
            fonts.drop_unused();
        }
    }

    fn mask_bytes(&self) -> KeptBytes {
        self.backend.kept_bytes() + self.pipeline.kept_bytes()
    }

    fn drop_unused_masks(&mut self) {
        self.backend.drop_unused();
        self.pipeline.drop_unused();
    }

    /// The fonts that the last script was drawn with.
    fn fonts(&self) -> &FontSet {
        let of_script = self.script_fonts.last();
        of_script.unwrap_or_else(|| self.context.fonts())
    }
}
