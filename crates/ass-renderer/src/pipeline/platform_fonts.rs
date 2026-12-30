//! What a platform says about its fonts, like the font providers of libass.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};

use super::shaping::with_aliases;

/// Picks fonts as the platform does: `DirectWrite`, `CoreText` or fontconfig.
/// Without one, text that the script's fonts do not have is drawn in fonts from
/// a built-in list, which can be others than the platform's own programs, and
/// libass, use.
///
/// # Example
///
/// ```
/// use ass_renderer::pipeline::platform_fonts::PlatformFonts;
/// use ass_renderer::renderer::RenderContext;
///
/// struct Japanese;
///
/// impl PlatformFonts for Japanese {
///     fn fallback(&self, _family: &str, _ch: Option<char>) -> Option<String> {
///         Some("Yu Gothic".into())
///     }
/// }
///
/// let mut context = RenderContext::new(1920, 1080);
/// context.set_platform_fonts(Japanese);
/// ```
pub trait PlatformFonts: Send + Sync {
    /// The families to look for, in order, when a script asks for `family`.
    /// These are `family` itself and copies of it that ass-rs knows, unless the
    /// platform knows better.
    fn substitutes(&self, family: &str) -> Vec<String> {
        with_aliases(family)
    }

    /// The family to draw `ch` in, which neither `family` nor the default one
    /// has. Without a character, the family that stands in for both of them.
    fn fallback(&self, family: &str, ch: Option<char>) -> Option<String>;
}
