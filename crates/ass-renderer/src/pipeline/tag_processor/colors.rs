//! The colour and alpha tags. `\alpha` sets the alpha of all four colours, so
//! whichever of it and `\1a` to `\4a` comes last wins, and a `\t` moves each
//! alpha from its own value.

use super::step::Step;
use super::tag_name::TagName;
use super::ColorOverrides;

impl ColorOverrides {
    /// Apply the colour or alpha tag `name`, with the colours of the style.
    pub(super) fn apply(&mut self, name: TagName, step: Step, style: &[[u8; 4]; 4]) {
        let [primary, secondary, outline, shadow] = *style;
        match name {
            TagName::C | TagName::Color1 => step.color(&mut self.primary, primary),
            TagName::Color2 => step.color(&mut self.secondary, secondary),
            TagName::Color3 => step.color(&mut self.outline, outline),
            TagName::Color4 => step.color(&mut self.shadow, shadow),
            _ => {
                let alphas = [
                    (TagName::Alpha1, &mut self.alpha1, primary),
                    (TagName::Alpha2, &mut self.alpha2, secondary),
                    (TagName::Alpha3, &mut self.alpha3, outline),
                    (TagName::Alpha4, &mut self.alpha4, shadow),
                ];
                for (own_name, alpha, style) in alphas {
                    if name == own_name || name == TagName::Alpha {
                        step.opacity(alpha, style[3]);
                    }
                }
            }
        }
    }
}
