//! What a run is shaped with besides its font family and size: the style of
//! its face and the font features libass turns on or off.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use core::ops::RangeTo;

use rustybuzz::Feature;
use ttf_parser::Tag;

/// The weight of text that is not bold.
pub(crate) const REGULAR: u16 = 400;
/// The weight of bold text.
pub(crate) const BOLD: u16 = 700;

/// The style and font features of a run. The default is an upright face of
/// normal weight without kerning, which libass only applies to scripts that
/// ask for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShapeStyle {
    /// Prefer a face of this weight: 400 is regular, 700 is bold.
    pub weight: u16,
    /// Prefer an italic face.
    pub italic: bool,
    /// Kern the text: the script's `Kerning` header.
    pub kerning: bool,
    /// The run has letter spacing (`\fsp`). libass then shapes every
    /// character on its own, without kerning or ligatures.
    pub spaced: bool,
    /// The language of the text, as its two-letter ISO 639-1 code: the script's
    /// `Language` header. Without one it is the usual language of each writing
    /// system.
    pub language: Option<[u8; 2]>,
}

impl Default for ShapeStyle {
    fn default() -> Self {
        Self {
            weight: REGULAR,
            italic: false,
            kerning: false,
            spaced: false,
            language: None,
        }
    }
}

/// Every cluster of a run, as a range the shaper treats like a part of it.
/// rustybuzz leaves a right-to-left run in reverse order when kerning is off
/// for the whole buffer (`..`) and the font has a `kern` table; kerning that
/// is off for a range keeps the order.
const ALL_CLUSTERS: RangeTo<usize> = ..(u32::MAX as usize - 1);

impl ShapeStyle {
    /// The font features to shape with, including the vertical forms of an
    /// `@` font when `vertical`. Characters that are shaped `apart` have no
    /// kerning.
    pub(super) fn features(self, vertical: bool, apart: bool) -> Vec<Feature> {
        let feature = |tag, on| Feature::new(Tag::from_bytes(tag), u32::from(on), ..);
        let mut features = Vec::with_capacity(5);
        if !self.kerning || apart {
            features.push(Feature::new(Tag::from_bytes(b"kern"), 0, ALL_CLUSTERS));
        }
        if self.spaced {
            features.extend([feature(b"liga", false), feature(b"clig", false)]);
        }
        if vertical {
            features.extend([feature(b"vert", true), feature(b"vkna", true)]);
        }
        features
    }
}

#[cfg(test)]
mod tests {
    use super::ShapeStyle;

    /// Tags and values of the features `style` shapes with.
    fn features(style: ShapeStyle, vertical: bool) -> Vec<(String, u32)> {
        style
            .features(vertical, style.spaced)
            .iter()
            .map(|feature| (feature.tag.to_string(), feature.value))
            .collect()
    }

    fn on_off(list: &[(&str, u32)]) -> Vec<(String, u32)> {
        list.iter()
            .map(|(tag, value)| ((*tag).to_string(), *value))
            .collect()
    }

    #[test]
    fn kerning_is_off_unless_asked_for() {
        let mut style = ShapeStyle::default();
        assert_eq!(features(style, false), on_off(&[("kern", 0)]));
        style.kerning = true;
        assert_eq!(features(style, false), on_off(&[]));
    }

    #[test]
    fn spaced_text_has_no_kerning_or_ligatures() {
        let style = ShapeStyle {
            kerning: true,
            spaced: true,
            ..ShapeStyle::default()
        };
        assert_eq!(
            features(style, false),
            on_off(&[("kern", 0), ("liga", 0), ("clig", 0)])
        );
    }

    #[test]
    fn vertical_fonts_use_their_vertical_forms() {
        assert_eq!(
            features(ShapeStyle::default(), true),
            on_off(&[("kern", 0), ("vert", 1), ("vkna", 1)])
        );
    }
}
