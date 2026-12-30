//! How bold a script asks its text to be.

use crate::pipeline::shaping::{BOLD, REGULAR};
use crate::utils::c_atoi;

/// The number of a `\b` or a style's `Bold`: 0, 1 or a weight from 100 up.
///
/// Like libass, 0 and 400 are not the same (nor are 1 and 700), though they
/// give text the same weight: a new run of text starts between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Boldness(i32);

impl Boldness {
    /// The weight of the style of a script without styles.
    pub(crate) const BUILT_IN: Self = Self(200);

    /// The boldness of a style whose `Bold` is on or off.
    pub(crate) fn of_style(is_bold: bool) -> Self {
        Self(is_bold.into())
    }

    /// The boldness a `\b` asks for, `None` for the style's.
    pub(super) fn of_tag(value: &str) -> Option<Self> {
        Some(c_atoi(value))
            .filter(|&number| matches!(number, 0 | 1 | 100..))
            .map(Self)
    }

    /// The weight of the font: 400 is regular, 700 is bold.
    #[must_use]
    pub fn weight(self) -> u16 {
        match self.0 {
            0 => REGULAR,
            1 => BOLD,
            weight => u16::try_from(weight).unwrap_or(u16::MAX),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Boldness;

    #[test]
    fn numbers_are_flags_or_weights_from_100_up() {
        let weights = ["0", "1", "100", "650x", "99999"].map(Boldness::of_tag);
        let weights = weights.map(|bold| bold.map(Boldness::weight));
        assert_eq!(weights, [400, 700, 100, 650, u16::MAX].map(Some));
        assert_eq!(["2", "99", "-1"].map(Boldness::of_tag), [None; 3]);
    }

    #[test]
    fn the_same_weight_can_be_another_boldness() {
        assert_ne!(Boldness::of_tag("400"), Some(Boldness::of_style(false)));
        assert_eq!(Boldness::of_tag("1"), Some(Boldness::of_style(true)));
    }
}
