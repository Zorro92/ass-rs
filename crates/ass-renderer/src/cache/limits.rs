//! How much memory the caches of a renderer may take, and how much they do.

use core::ops::Add;

/// The memory that a [`Renderer`](crate::Renderer) may take for what it keeps
/// between frames, in bytes. What was used last is kept. The rest is made again
/// when it is needed, so a lower limit costs time but changes no pixel.
///
/// The limits are checked between frames, as in libass. What the last frame
/// needed is kept even if it is more, and so is what it adds until the next one.
/// By default there are only the limits that every cache has of its own, about
/// 370 MiB together for masks and 270 MiB for fonts. Higher ones have no effect.
///
/// Fonts that are given to the renderer stay in memory besides this.
///
/// # Example
///
/// ```
/// use ass_renderer::cache::CacheLimits;
/// use ass_renderer::{BackendType, RenderContext, Renderer};
///
/// # fn main() -> Result<(), ass_renderer::RenderError> {
/// let mut renderer = Renderer::new(BackendType::Software, RenderContext::new(1920, 1080))?;
/// renderer.set_cache_limits(CacheLimits {
///     masks: 64 << 20,
///     fonts: 48 << 20,
/// });
/// assert_eq!(renderer.cache_usage().total(), 0);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheLimits {
    /// For the masks of glyphs, texts, drawings and clips, and the outlines of
    /// drawings and borders.
    pub masks: usize,
    /// For installed font files, what was read from fonts, and shaped texts.
    pub fonts: usize,
}

impl Default for CacheLimits {
    fn default() -> Self {
        Self {
            masks: usize::MAX,
            fonts: usize::MAX,
        }
    }
}

/// The memory that a [`Renderer`](crate::Renderer) takes for what it keeps
/// between frames, in bytes. It is an estimate that is rather too high: what two
/// caches share, such as the file of a font that text was shaped with, counts
/// for both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheUsage {
    /// What [`CacheLimits::masks`] limits.
    pub masks: usize,
    /// What [`CacheLimits::fonts`] limits.
    pub fonts: usize,
}

impl CacheUsage {
    /// The bytes that are taken in all.
    #[must_use]
    pub const fn total(&self) -> usize {
        self.masks + self.fonts
    }
}

/// The bytes that a cache takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeptBytes {
    /// For all it keeps.
    pub all: usize,
    /// For what was used since unused values were dropped last.
    pub used: usize,
}

impl KeptBytes {
    /// Whether unused values have to go for a limit of `max_bytes`. Half of it
    /// is for the values that were used since the last time.
    pub(crate) const fn is_beyond(&self, max_bytes: usize) -> bool {
        self.all > max_bytes || self.used > max_bytes / 2
    }
}

impl Add for KeptBytes {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            all: self.all + other.all,
            used: self.used + other.used,
        }
    }
}
