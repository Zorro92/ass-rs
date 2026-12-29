//! Reading the override blocks of an event in the order of its text, as
//! libass does: the tags in a `\t` apply where it stands, as far as it is at
//! the moment, and what they leave is what the next tag starts from.

#[cfg(feature = "nostd")]
use alloc::string::ToString;
#[cfg(not(feature = "nostd"))]
use std::string::ToString;

use super::karaoke::KaraokeData;
use super::split::{split_tags, Tag};
use super::step::Step;
use super::timing::TransformTiming;
use super::{ProcessedTags, StyleValues, TagContext};
use crate::pipeline::edge_blur;
use crate::pipeline::shaping::{BOLD, REGULAR};
use crate::utils::{c_atof, c_atoi};

/// The largest `\blur`.
const MAX_BLUR: f32 = 100.0;

/// The tags read so far of an event.
pub(crate) struct TagReader<'c> {
    pub(super) context: &'c TagContext<'c>,
    /// The style in force, which a `\r` can change.
    style: StyleValues,
    /// What the tags say about the text that follows.
    pub(crate) tags: ProcessedTags,
}

impl<'c> TagReader<'c> {
    pub(crate) fn new(context: &'c TagContext<'c>) -> Self {
        Self {
            context,
            style: context.style,
            tags: ProcessedTags::default(),
        }
    }

    /// Read the inside of an override block.
    pub(crate) fn read_block(&mut self, block: &str) {
        self.read(block, 1.0, false);
    }

    /// Read `tags`, moving values `progress` of the way. In a `\t` (`nested`)
    /// another one changes the progress of the tags after it as well.
    fn read(&mut self, tags: &str, mut progress: f64, nested: bool) {
        for tag in split_tags(tags) {
            if tag.name == "t" {
                let inner = self.read_transform(&tag);
                progress = if nested { inner } else { progress };
            } else {
                self.apply(&tag, progress);
            }
        }
    }

    /// Read a `\t`: `(tags)`, `(accel,tags)`, `(start,end,tags)` or
    /// `(start,end,accel,tags)`. Returns how far it is.
    fn read_transform(&mut self, tag: &Tag) -> f64 {
        self.tags.has_transform = true;
        let (tags, numbers) = tag.args.split_last().unwrap_or((&"", &[]));
        let timing = TransformTiming::parse(numbers);
        let progress = timing
            .unwrap_or_default()
            .progress(self.context.now_ms, self.context.duration_ms);
        if tag.holds_tags && timing.is_some() {
            self.read(tags, progress, true);
        }
        progress
    }

    fn apply(&mut self, tag: &Tag, progress: f64) {
        let value = tag.value();
        let step = Step { value, progress };
        let style = &self.style;
        let tags = &mut self.tags;
        let (font, format) = (&mut tags.font, &mut tags.formatting);
        match tag.name {
            "fs" => step.font_size(&mut font.size, style.font_size),
            "fscx" => step.length(&mut font.scale_x, style.scale.0),
            "fscy" => step.length(&mut font.scale_y, style.scale.1),
            "fsc" => (font.scale_x, font.scale_y) = (None, None),
            "fsp" => step.number(&mut font.spacing, style.spacing),
            "fn" => {
                let name = value.filter(|&name| name != "0").map(str::trim_start);
                font.name = name.map(ToString::to_string);
            }
            "frx" => step.number(&mut font.rotation_x, 0.0),
            "fry" => step.number(&mut font.rotation_y, 0.0),
            "frz" | "fr" => step.number(&mut font.rotation_z, style.angle),
            "fax" => step.number(&mut tags.shear_x, 0.0),
            "fay" => step.number(&mut tags.shear_y, 0.0),
            "b" => format.weight = value.and_then(font_weight),
            "i" => step.flag(&mut format.italic),
            "u" => step.flag(&mut format.underline),
            "s" => step.flag(&mut format.strikeout),
            "bord" => {
                step.length(&mut format.border_x, style.border);
                step.length(&mut format.border_y, style.border);
            }
            "xbord" => step.length(&mut format.border_x, style.border),
            "ybord" => step.length(&mut format.border_y, style.border),
            "shad" => {
                step.length(&mut format.shadow_x, style.shadow);
                step.length(&mut format.shadow_y, style.shadow);
            }
            "xshad" => step.number(&mut format.shadow_x, style.shadow),
            "yshad" => step.number(&mut format.shadow_y, style.shadow),
            "blur" => {
                step.length(&mut format.blur, 0.0);
                format.blur = format.blur.map(|blur| blur.min(MAX_BLUR));
            }
            "be" => {
                let from = f64::from(format.blur_edges.unwrap_or(0.0));
                format.blur_edges = value.map(|value| {
                    let passes = step.between(from, c_atof(value));
                    edge_blur::passes(passes as f32) as f32
                });
            }
            "c" | "1c" | "2c" | "3c" | "4c" | "alpha" | "1a" | "2a" | "3a" | "4a" => {
                tags.colors.apply(tag.name, step, &style.colors);
            }
            "p" => tags.drawing_mode = Some(drawing_level(value)),
            "pbo" => tags.baseline_offset = Some(value.map_or(0.0, c_atof).trunc() as f32),
            "k" | "kf" | "K" | "ko" | "kt" => tags
                .karaoke
                .get_or_insert_with(KaraokeData::default)
                .apply(tag.name, value),
            "r" => {
                let name = value.unwrap_or_default();
                tags.reset_overrides(name);
                self.style = (self.context.named_style)(name).unwrap_or(self.context.style);
            }
            _ => self.apply_event_tag(tag, progress),
        }
    }
}

/// The weight a `\b` asks for, `None` for the style's.
fn font_weight(value: &str) -> Option<u16> {
    match c_atoi(value) {
        0 => Some(REGULAR),
        1 => Some(BOLD),
        weight @ 100.. => Some(u16::try_from(weight).unwrap_or(u16::MAX)),
        _ => None,
    }
}

/// The level of a `\p`, 0 for text. libass shifts a 32-bit integer by it, so
/// the levels repeat after 32.
fn drawing_level(value: Option<&str>) -> u8 {
    match value.map_or(0, c_atoi) {
        level @ 1.. => ((level - 1) % 32 + 1) as u8,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{drawing_level, font_weight};

    #[test]
    fn weights_are_flags_or_from_100_up() {
        let weights = ["0", "1", "100", "650x", "99999"].map(font_weight);
        assert_eq!(weights, [400, 700, 100, 650, u16::MAX].map(Some));
        assert_eq!(["2", "99", "-1"].map(font_weight), [None; 3]);
    }

    #[test]
    fn drawing_levels_repeat() {
        let levels = [None, Some("-3"), Some("2x"), Some("257"), Some("288")];
        assert_eq!(levels.map(drawing_level), [0, 0, 2, 1, 32]);
    }
}
