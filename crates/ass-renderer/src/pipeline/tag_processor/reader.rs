//! Reading the override blocks of an event in the order of its text, as
//! libass does: the tags in a `\t` apply where it stands, as far as it is at
//! the moment, and what they leave is what the next tag starts from.

#[cfg(feature = "nostd")]
use alloc::string::ToString;
use core::ops::RangeInclusive;
#[cfg(not(feature = "nostd"))]
use std::string::ToString;

use super::karaoke::KaraokeData;
use super::split::{split_tags, Tag};
use super::step::Step;
use super::tag_name::TagName;
use super::timing::TransformTiming;
use super::{Boldness, ProcessedTags, StyleValues, TagContext};
use crate::pipeline::edge_blur;
use crate::utils::{c_atof, c_atoi};

/// The largest `\blur`.
const MAX_BLUR: f64 = 100.0;

/// The tags read so far of an event.
pub(crate) struct TagReader<'c> {
    pub(super) context: &'c TagContext<'c>,
    /// The style in force, which a `\r` can change.
    style: StyleValues,
    /// What the tags say about the text that follows.
    pub(crate) tags: ProcessedTags,
    /// The times after the start of the event, in milliseconds, at which all
    /// the tags say the same.
    pub(crate) standstill: RangeInclusive<i32>,
}

impl<'c> TagReader<'c> {
    pub(crate) fn new(context: &'c TagContext<'c>) -> Self {
        Self {
            context,
            style: context.style,
            tags: ProcessedTags::default(),
            standstill: i32::MIN..=i32::MAX,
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
            if tag.name == TagName::T {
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
        let (now, duration) = (self.context.now_ms, self.context.duration_ms);
        let animation = timing.unwrap_or_default();
        let progress = animation.progress(now, duration);
        let (from, to) = animation.standstill(now, duration).into_inner();
        let (earliest, latest) = (*self.standstill.start(), *self.standstill.end());
        self.standstill = earliest.max(from)..=latest.min(to);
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
            TagName::Fs => step.font_size(&mut font.size, style.font_size),
            TagName::Fscx => step.scale(&mut font.scale_x, style.scale.0),
            TagName::Fscy => step.scale(&mut font.scale_y, style.scale.1),
            TagName::Fsc => (font.scale_x, font.scale_y) = (None, None),
            TagName::Fsp => step.number(&mut font.spacing, style.spacing),
            TagName::Fn => {
                let name = value.filter(|&name| name != "0").map(str::trim_start);
                font.name = name.map(ToString::to_string);
            }
            TagName::Frx => step.number(&mut font.rotation_x, 0.0),
            TagName::Fry => step.number(&mut font.rotation_y, 0.0),
            TagName::Frz | TagName::Fr => step.number(&mut font.rotation_z, style.angle),
            TagName::Fax => step.number(&mut tags.shear_x, 0.0),
            TagName::Fay => step.number(&mut tags.shear_y, 0.0),
            TagName::B => format.bold = value.and_then(Boldness::of_tag),
            TagName::I => step.flag(&mut format.italic),
            TagName::U => step.flag(&mut format.underline),
            TagName::S => step.flag(&mut format.strikeout),
            TagName::Bord => {
                step.length(&mut format.border_x, style.border);
                step.length(&mut format.border_y, style.border);
            }
            TagName::Xbord => step.length(&mut format.border_x, style.border),
            TagName::Ybord => step.length(&mut format.border_y, style.border),
            TagName::Shad => {
                step.length(&mut format.shadow_x, style.shadow);
                step.length(&mut format.shadow_y, style.shadow);
            }
            TagName::Xshad => step.number(&mut format.shadow_x, style.shadow),
            TagName::Yshad => step.number(&mut format.shadow_y, style.shadow),
            TagName::Blur => {
                step.length(&mut format.blur, 0.0);
                format.blur = format.blur.map(|blur| blur.min(MAX_BLUR));
            }
            TagName::Be => {
                let from = format.blur_edges.unwrap_or(0.0);
                format.blur_edges = value.map(|value| {
                    let passes = step.between(from, c_atof(value));
                    edge_blur::passes(passes).into()
                });
            }
            TagName::C
            | TagName::Color1
            | TagName::Color2
            | TagName::Color3
            | TagName::Color4
            | TagName::Alpha
            | TagName::Alpha1
            | TagName::Alpha2
            | TagName::Alpha3
            | TagName::Alpha4 => {
                tags.colors.apply(tag.name, step, &style.colors);
            }
            TagName::P => tags.drawing_mode = Some(drawing_level(value)),
            TagName::Pbo => tags.baseline_offset = Some(value.map_or(0.0, c_atof).trunc()),
            TagName::K | TagName::Kf | TagName::UpperK | TagName::Ko | TagName::Kt => tags
                .karaoke
                .get_or_insert_with(KaraokeData::default)
                .apply(tag.name, value),
            TagName::R => {
                let name = value.unwrap_or_default();
                tags.reset_overrides(name);
                self.style = (self.context.named_style)(name).unwrap_or(self.context.style);
            }
            _ => self.apply_event_tag(tag, progress),
        }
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
    use super::drawing_level;

    #[test]
    fn drawing_levels_repeat() {
        let levels = [None, Some("-3"), Some("2x"), Some("257"), Some("288")];
        assert_eq!(levels.map(drawing_level), [0, 0, 2, 1, 32]);
    }
}
