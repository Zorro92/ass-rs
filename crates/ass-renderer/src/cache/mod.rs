//! Caching system for expensive operations

use crate::pipeline::drawing::DrawingOutline;
use crate::pipeline::shaping::ShapedText;
use crate::utils::LimitedCache;

mod limits;

pub use limits::{CacheLimits, CacheUsage, KeptBytes};

#[cfg(not(feature = "nostd"))]
use std::collections::HashMap;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

#[cfg(feature = "nostd")]
use alloc::collections::BTreeMap as HashMap;
#[cfg(feature = "nostd")]
use alloc::{string::String, sync::Arc};

/// The memory that the outlines of drawings may take by default.
const DRAWING_OUTLINES: usize = 32 << 20;

/// Cache key for shaped text
#[derive(Debug, Clone, Hash, Eq, PartialEq, Ord, PartialOrd)]
pub struct TextCacheKey {
    /// Text content to be shaped
    pub text: String,
    /// Font family name
    pub font_family: String,
    /// Font size (rounded to avoid float comparison issues)
    pub font_size: u32,
    /// Whether text should be bold
    pub bold: bool,
    /// Whether text should be italic
    pub italic: bool,
}

/// Cache key for drawing paths
#[derive(Debug, Clone, Hash, Eq, PartialEq, Ord, PartialOrd)]
pub struct DrawingCacheKey {
    /// Drawing commands as string
    pub commands: String,
}

/// Render cache for expensive operations
pub struct RenderCache {
    /// Cache for shaped text
    shaped_text_cache: HashMap<TextCacheKey, Arc<ShapedText>>,
    max_shaped_entries: usize,

    /// Cache for drawing paths
    drawing_cache: LimitedCache<DrawingCacheKey, Option<DrawingOutline>>,

    /// Cache statistics
    pub stats: CacheStats,
}

/// Cache statistics for monitoring
#[derive(Debug, Default, Clone)]
pub struct CacheStats {
    /// Number of text cache hits
    pub text_hits: usize,
    /// Number of text cache misses
    pub text_misses: usize,
    /// Number of drawing cache hits
    pub drawing_hits: usize,
    /// Number of drawing cache misses
    pub drawing_misses: usize,
    /// Number of shaped texts that were dropped for others
    pub evictions: usize,
}

impl RenderCache {
    /// Create a new render cache
    pub fn new() -> Self {
        Self::with_limits(1000, DRAWING_OUTLINES)
    }

    /// Create with custom limits: a number of shaped texts, and the bytes that
    /// the outlines of drawings may take together
    pub fn with_limits(max_shaped: usize, max_drawing_bytes: usize) -> Self {
        Self {
            shaped_text_cache: HashMap::new(),
            max_shaped_entries: max_shaped,
            drawing_cache: LimitedCache::new(max_drawing_bytes),
            stats: CacheStats::default(),
        }
    }

    /// Get shaped text from cache
    pub fn get_shaped_text(&mut self, key: &TextCacheKey) -> Option<Arc<ShapedText>> {
        if let Some(shaped) = self.shaped_text_cache.get(key) {
            self.stats.text_hits += 1;
            Some(Arc::clone(shaped))
        } else {
            self.stats.text_misses += 1;
            None
        }
    }

    /// Store shaped text in cache
    pub fn store_shaped_text(&mut self, key: TextCacheKey, shaped: ShapedText) -> Arc<ShapedText> {
        // Evict if at capacity
        if self.shaped_text_cache.len() >= self.max_shaped_entries {
            // Simple LRU: remove first item (not ideal but simple)
            if let Some(first_key) = self.shaped_text_cache.keys().next().cloned() {
                self.shaped_text_cache.remove(&first_key);
                self.stats.evictions += 1;
            }
        }

        let arc_shaped = Arc::new(shaped);
        self.shaped_text_cache.insert(key, Arc::clone(&arc_shaped));
        arc_shaped
    }

    /// The outline of a drawing from the cache, or else what `parse` makes of
    /// it: `None` when it cannot be drawn.
    pub fn get_or_parse_drawing(
        &mut self,
        key: DrawingCacheKey,
        parse: impl FnOnce(&str) -> Option<DrawingOutline>,
    ) -> Option<DrawingOutline> {
        if let Some(outline) = self.drawing_cache.get(&key) {
            self.stats.drawing_hits += 1;
            return outline.as_ref().clone();
        }
        self.stats.drawing_misses += 1;
        let outline = parse(&key.commands);
        let points = outline.as_ref().map_or(0, DrawingOutline::size);
        let size = size_of::<DrawingCacheKey>() + key.commands.len() + points;
        self.drawing_cache
            .store(key, Arc::new(outline.clone()), size);
        outline
    }

    /// The bytes that the outlines of drawings take.
    pub(crate) const fn drawing_bytes(&self) -> KeptBytes {
        self.drawing_cache.kept_bytes()
    }

    /// Drop the outlines of drawings that were not used since the last time.
    pub(crate) fn drop_unused_drawings(&mut self) {
        self.drawing_cache.drop_unused();
    }

    /// Clear all caches
    pub fn clear(&mut self) {
        self.shaped_text_cache.clear();
        self.drawing_cache.clear();
        self.stats = CacheStats::default();
    }

    /// Get cache statistics
    pub fn stats(&self) -> &CacheStats {
        &self.stats
    }

    /// Print cache statistics
    pub fn print_stats(&self) {
        #[cfg(not(feature = "nostd"))]
        let text_ratio = if self.stats.text_hits + self.stats.text_misses > 0 {
            self.stats.text_hits as f64 / (self.stats.text_hits + self.stats.text_misses) as f64
        } else {
            0.0
        };

        #[cfg(not(feature = "nostd"))]
        let drawing_ratio = if self.stats.drawing_hits + self.stats.drawing_misses > 0 {
            self.stats.drawing_hits as f64
                / (self.stats.drawing_hits + self.stats.drawing_misses) as f64
        } else {
            0.0
        };

        #[cfg(not(feature = "nostd"))]
        eprintln!("=== Cache Statistics ===");
        #[cfg(not(feature = "nostd"))]
        eprintln!(
            "Text Cache: {} entries, {:.1}% hit rate ({}/{} hits)",
            self.shaped_text_cache.len(),
            text_ratio * 100.0,
            self.stats.text_hits,
            self.stats.text_hits + self.stats.text_misses
        );
        #[cfg(not(feature = "nostd"))]
        eprintln!(
            "Drawing Cache: {:.1}% hit rate ({}/{} hits)",
            drawing_ratio * 100.0,
            self.stats.drawing_hits,
            self.stats.drawing_hits + self.stats.drawing_misses
        );
        #[cfg(not(feature = "nostd"))]
        eprintln!("Total Evictions: {}", self.stats.evictions);
    }
}

impl Default for RenderCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{DrawingCacheKey, DrawingOutline, RenderCache};

    /// A drawing with `points` points that no other `number` has.
    fn drawing(number: usize, points: usize) -> DrawingCacheKey {
        let lines = "9 9 ".repeat(points);
        DrawingCacheKey {
            commands: format!("m {number} 0 l {lines}"),
        }
    }

    #[test]
    fn large_drawings_do_not_pile_up() {
        let mut cache = RenderCache::with_limits(10, 100_000);
        let mut parsed = |number| {
            let mut is_new = false;
            cache.get_or_parse_drawing(drawing(number, 1000), |commands| {
                is_new = true;
                DrawingOutline::parse(commands)
            });
            is_new
        };
        assert!((0..100).all(&mut parsed));
        assert!(!parsed(99), "the last one is kept");
        assert!(parsed(0), "the first one is dropped");
    }
}
