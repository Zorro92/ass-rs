//! The colour and alpha tags. `\alpha` sets the alpha of all four colours, so
//! whichever of it and `\1a` to `\4a` comes last wins, and a `\t` moves each
//! alpha from its own value.

use super::step::Step;
use super::ColorOverrides;

impl ColorOverrides {
    /// Apply the colour or alpha tag `name`, with the colours of the style.
    pub(super) fn apply(&mut self, name: &str, step: Step, style: &[[u8; 4]; 4]) {
        let [primary, secondary, outline, shadow] = *style;
        match name {
            "c" | "1c" => step.color(&mut self.primary, primary),
            "2c" => step.color(&mut self.secondary, secondary),
            "3c" => step.color(&mut self.outline, outline),
            "4c" => step.color(&mut self.shadow, shadow),
            _ => {
                let alphas = [
                    ("1a", &mut self.alpha1, primary),
                    ("2a", &mut self.alpha2, secondary),
                    ("3a", &mut self.alpha3, outline),
                    ("4a", &mut self.alpha4, shadow),
                ];
                for (own_name, alpha, style) in alphas {
                    if name == own_name || name == "alpha" {
                        step.opacity(alpha, style[3]);
                    }
                }
            }
        }
    }
}
