//! Tags that belong to the whole event: `\pos`, `\move`, `\org`, `\an`/`\a`
//! and the fades, of which libass takes the first one in the text, and those
//! whose state at the end of the text counts.

use super::alignment::{parse_alignment_tag, AlignmentTag};
use super::fade::fade_alpha;
use super::reader::TagReader;
use super::split::Tag;
use super::tag_name::TagName;
use super::types::ProcessedTags;
use crate::utils::{c_atof, c_atoi};

impl TagReader<'_> {
    /// Apply a tag that says something about the whole event. In a `\t` only
    /// the rectangle of a clip moves with its `progress`.
    pub(super) fn apply_event_tag(&mut self, tag: &Tag, progress: f64) {
        let context = self.context;
        let tags = &mut self.tags;
        let args = tag.args.as_slice();
        match tag.name {
            TagName::Pos if !tags.is_positioned() => tags.position = point(args),
            TagName::Move if !tags.is_positioned() => tags.movement = movement(args),
            TagName::Org => tags.origin = tags.origin.or_else(|| point(args)),
            TagName::An | TagName::A => {
                tags.set_alignment(tag.name.as_str(), tag.value().unwrap_or_default())
            }
            TagName::Fad | TagName::Fade => {
                let fade = || fade_alpha(args, context.now_ms, context.duration_ms);
                tags.fade = tags.fade.or_else(fade);
            }
            TagName::Clip => tags.set_clip(args, false, progress, context.play_res),
            TagName::Iclip => tags.set_clip(args, true, progress, context.play_res),
            TagName::Q => {
                let style = tag.value().map(c_atoi).map(u8::try_from);
                let valid = style.and_then(Result::ok).filter(|&style| style <= 3);
                tags.formatting.wrap_style = Some(valid.unwrap_or(context.wrap_style));
            }
            TagName::Fe => tags.formatting.encoding = tag.value().map(c_atoi),
            _ => {}
        }
    }
}

/// The two numbers of a `\pos` or an `\org`.
fn point(args: &[&str]) -> Option<(f64, f64)> {
    match args {
        [x, y] => Some((c_atof(x), c_atof(y))),
        _ => None,
    }
}

/// The two places of a `\move` and its times in milliseconds, which are 0 for
/// the whole event.
fn movement(args: &[&str]) -> Option<(f64, f64, f64, f64, i32, i32)> {
    let (places, times) = args.split_at_checked(4)?;
    let (start, end) = match times {
        [] => (0, 0),
        [start, end] => (c_atoi(start), c_atoi(end)),
        _ => return None,
    };
    let (start, end) = (start.min(end), start.max(end));
    let (start, end) = if end <= 0 { (0, 0) } else { (start, end) };
    let place = |index: usize| c_atof(places[index]);
    Some((place(0), place(1), place(2), place(3), start, end))
}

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

    /// Apply an `\an` or `\a` tag (`name`). An invalid value counts as the
    /// first one too.
    fn set_alignment(&mut self, name: &str, value: &str) {
        if self.formatting.alignment.is_none() {
            self.formatting.alignment = Some(match parse_alignment_tag(name, value) {
                Some(numpad) => AlignmentTag::Numpad(numpad),
                None => AlignmentTag::OfStyle(self.reset.clone()),
            });
        }
    }

    /// Take the settings that belong to the whole event from `other`.
    pub(crate) fn copy_event_tags(&mut self, other: &Self) {
        self.position = other.position;
        self.movement = other.movement;
        self.origin = other.origin;
        self.has_transform = other.has_transform;
        self.clip.clone_from(&other.clip);
        self.clip_drawing.clone_from(&other.clip_drawing);
        let alignment = &other.formatting.alignment;
        self.formatting.alignment.clone_from(alignment);
        self.formatting.wrap_style = other.formatting.wrap_style;
    }
}

#[cfg(test)]
mod tests {
    use super::movement;

    #[test]
    fn a_movement_has_four_or_six_numbers() {
        let read = |args: &[&str]| movement(args).map(|(.., start, end)| (start, end));
        let places = ["1", "2", "3", "4"];
        assert_eq!(movement(&places), Some((1.0, 2.0, 3.0, 4.0, 0, 0)));
        assert_eq!(read(&places[..3]), None);
        assert_eq!(read(&[&places[..], &["5"]].concat()), None);
        assert_eq!(read(&[&places[..], &["9", "5"]].concat()), Some((5, 9)));
        assert_eq!(read(&[&places[..], &["-9", "5"]].concat()), Some((-9, 5)));
        assert_eq!(read(&[&places[..], &["-9", "0"]].concat()), Some((0, 0)));
    }
}
