//! `\r`: reset the running override state the way libass does.

use super::ProcessedTags;

#[cfg(feature = "nostd")]
use alloc::string::ToString;
#[cfg(not(feature = "nostd"))]
use std::string::ToString;

impl ProcessedTags {
    /// Apply `\r` (empty `name`) or `\rName`.
    ///
    /// libass resets every per-character property (colours, alpha, font, size,
    /// weight, slant, decorations, border, shadow, scale, spacing, blur,
    /// rotation, shear) to the event's style, or to the style called `name`.
    /// Settings that apply to the whole event (`\pos`, `\move`, `\org`,
    /// `\clip`, `\fad`, `\an`, `\q`, `\p`, `\pbo`) and karaoke timing are
    /// kept. `name` is recorded in [`ProcessedTags::reset`] and resolved
    /// against the script's styles when the event is built.
    pub(super) fn reset_overrides(&mut self, name: &str) {
        let previous = core::mem::take(self);
        self.copy_event_tags(&previous);
        self.fade = previous.fade;
        self.drawing_mode = previous.drawing_mode;
        self.karaoke = previous.karaoke;
        self.baseline_offset = previous.baseline_offset;
        self.line_breaks = previous.line_breaks;
        self.nbsp_positions = previous.nbsp_positions;
        self.formatting.margin_l = previous.formatting.margin_l;
        self.formatting.margin_r = previous.formatting.margin_r;
        self.formatting.margin_v = previous.formatting.margin_v;
        self.reset = (!name.is_empty()).then(|| name.to_string());
    }
}
