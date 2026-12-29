//! Tags that belong to the whole event: `\pos`, `\move`, `\org` and
//! `\an`/`\a`, of which libass takes the first one in the text, and those
//! whose state at the end of the text counts.

use super::alignment::parse_alignment_tag;
use super::parse::{parse_move_args, parse_pos_args};
use super::types::ProcessedTags;

impl ProcessedTags {
    /// Whether a `\pos` or a `\move` places the event.
    pub(crate) fn is_positioned(&self) -> bool {
        self.position.is_some() || self.movement.is_some()
    }

    /// Whether the event stays where its tags and margins put it when it
    /// covers another one.
    pub(crate) fn is_pinned(&self) -> bool {
        self.is_positioned() || self.origin.is_some() || self.has_transform
    }

    /// Apply a `\pos` tag.
    pub(crate) fn set_position(&mut self, args: &str) {
        if !self.is_positioned() {
            self.position = parse_pos_args(args);
        }
    }

    /// Apply a `\move` tag.
    pub(crate) fn set_movement(&mut self, args: &str) {
        if !self.is_positioned() {
            self.movement = parse_move_args(args);
        }
    }

    /// Apply an `\org` tag.
    pub(crate) fn set_origin(&mut self, args: &str) {
        self.origin = self.origin.or_else(|| parse_pos_args(args));
    }

    /// Apply an `\an` or `\a` tag (`name`). An invalid value stands for the
    /// style's alignment and counts as the first one too.
    pub(crate) fn set_alignment(&mut self, name: &str, args: &str) {
        if !self.formatting.alignment_read {
            self.formatting.alignment = parse_alignment_tag(name, args);
            self.formatting.alignment_read = true;
        }
    }

    /// Take the settings that belong to the whole event from `other`.
    pub(crate) fn copy_event_tags(&mut self, other: &Self) {
        self.position = other.position;
        self.movement = other.movement;
        self.origin = other.origin;
        self.has_transform = other.has_transform;
        self.clip.clone_from(&other.clip);
        self.clip_animations.clone_from(&other.clip_animations);
        self.clip_drawing.clone_from(&other.clip_drawing);
        self.formatting.alignment = other.formatting.alignment;
        self.formatting.alignment_read = other.formatting.alignment_read;
        self.formatting.wrap_style = other.formatting.wrap_style;
    }
}
