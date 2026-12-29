//! The alphas of the four colours, kept as libass keeps them: `\alpha` sets
//! all four, so whichever of `\alpha` and `\1a`-`\4a` comes last wins, and
//! `\t` moves each alpha from its own current value.

use super::ColorOverrides;
use crate::pipeline::transform::{interpolate_alpha, AnimatableTag};

impl ColorOverrides {
    /// Set the alpha (255 opaque) of all four colours, as `\alpha` does.
    pub fn set_alpha(&mut self, alpha: u8) {
        for slot in self.alphas_mut() {
            *slot = Some(alpha);
        }
    }

    /// Move the alphas `target` animates `progress` of the way to its value,
    /// starting from their override or, where none is set, from `defaults`
    /// (the style's primary, secondary, outline and shadow alphas). Tags
    /// that animate something other than alpha change nothing.
    pub fn animate_alpha(&mut self, target: &AnimatableTag, progress: f32, defaults: [u8; 4]) {
        let (value, channels) = match *target {
            AnimatableTag::Alpha(value) => (value, [true; 4]),
            AnimatableTag::PrimaryAlpha(value) => (value, [true, false, false, false]),
            AnimatableTag::SecondaryAlpha(value) => (value, [false, true, false, false]),
            AnimatableTag::OutlineAlpha(value) => (value, [false, false, true, false]),
            AnimatableTag::ShadowAlpha(value) => (value, [false, false, false, true]),
            _ => return,
        };
        let slots = self.alphas_mut().into_iter().zip(defaults).zip(channels);
        for ((slot, default), animated) in slots {
            if animated {
                *slot = Some(interpolate_alpha(slot.unwrap_or(default), value, progress));
            }
        }
    }

    fn alphas_mut(&mut self) -> [&mut Option<u8>; 4] {
        [
            &mut self.alpha1,
            &mut self.alpha2,
            &mut self.alpha3,
            &mut self.alpha4,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::ColorOverrides;
    use crate::pipeline::transform::AnimatableTag;

    fn alphas(colors: &ColorOverrides) -> [Option<u8>; 4] {
        [colors.alpha1, colors.alpha2, colors.alpha3, colors.alpha4]
    }

    #[test]
    fn alpha_sets_all_four_colours() {
        let mut colors = ColorOverrides {
            alpha3: Some(255),
            ..ColorOverrides::default()
        };
        colors.set_alpha(7);
        assert_eq!(alphas(&colors), [Some(7); 4]);
    }

    #[test]
    fn each_animated_alpha_moves_from_its_own_value() {
        let defaults = [255, 200, 100, 0];
        let mut colors = ColorOverrides {
            alpha2: Some(0),
            ..ColorOverrides::default()
        };
        colors.animate_alpha(&AnimatableTag::Alpha(0), 0.5, defaults);
        assert_eq!(
            alphas(&colors),
            [Some(255), Some(128), Some(178), Some(128)]
        );
        colors.animate_alpha(&AnimatableTag::OutlineAlpha(255), 1.0, defaults);
        colors.animate_alpha(&AnimatableTag::FontSize(9.0), 1.0, defaults);
        assert_eq!(alphas(&colors), [Some(255), Some(128), Some(0), Some(128)]);
    }

    #[test]
    fn each_colour_alpha_animates_alone() {
        let channels = |target| {
            let mut colors = ColorOverrides::default();
            colors.animate_alpha(&target, 1.0, [9; 4]);
            alphas(&colors).map(|alpha| alpha.is_some())
        };
        let only = |i| core::array::from_fn::<bool, 4, _>(|j| j == i);
        assert_eq!(channels(AnimatableTag::PrimaryAlpha(1)), only(0));
        assert_eq!(channels(AnimatableTag::SecondaryAlpha(1)), only(1));
        assert_eq!(channels(AnimatableTag::OutlineAlpha(1)), only(2));
        assert_eq!(channels(AnimatableTag::ShadowAlpha(1)), only(3));
    }
}
