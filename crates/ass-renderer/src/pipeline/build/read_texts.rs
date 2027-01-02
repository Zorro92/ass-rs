//! Reading the texts of events, each only once if it can.
//!
//! What the tags of an event say only depends on the time while a `\t` is under
//! way, so what was read of a text is kept for the next frames until then.

use core::ops::RangeInclusive;
use std::sync::Arc;

use ass_core::parser::Event;

use super::style::OwnedStyle;
use crate::pipeline::tag_processor::TagContext;
use crate::pipeline::text_segmenter::{read_segments, Segments, TextSegment};
use crate::utils::{LimitedCache, Moment};

/// The memory that the texts may take.
const MAX_BYTES: usize = 8 << 20;

impl super::SoftwarePipeline {
    /// The text of `event`, drawn in `style`, with its tags as they are at
    /// a `moment`. A null character ends it.
    pub(super) fn read_text(
        &mut self,
        event: &Event,
        style: &Arc<OwnedStyle>,
        moment: Moment,
        banner: bool,
    ) -> Segments {
        let usage = Usage {
            style: Arc::clone(style),
            banner,
            duration_ms: moment.duration_ms,
        };
        if let Some(segments) = self.texts.get(event.text, &usage, moment.elapsed_ms) {
            return segments;
        }
        let context = TagContext {
            now_ms: moment.elapsed_ms,
            duration_ms: moment.duration_ms,
            wrap_style: self.wrap_style,
            play_res: (self.play_res_x.into(), self.play_res_y.into()),
            style: self.resolve_text_defaults(style).style_values(),
            named_style: &|name| {
                let style = self.styles.named(name)?;
                Some(self.resolve_text_defaults(style).style_values())
            },
        };
        let text = event.text.split('\0').next().unwrap_or_default();
        let (segments, times) = read_segments(text, &context, banner);
        self.texts.store(event.text, usage, times, &segments);
        segments
    }
}

/// What a text is read for.
struct Usage {
    /// The style of the event, in which its tags are read.
    style: Arc<OwnedStyle>,
    /// Whether the event is a banner.
    banner: bool,
    /// How long the event is shown, which a `\t` can take.
    duration_ms: i32,
}

/// What was read of a text.
struct ReadText {
    usage: Usage,
    /// The times after the start of the event, in milliseconds, at which its
    /// tags say this.
    times: RangeInclusive<i32>,
    segments: Vec<TextSegment>,
}

impl ReadText {
    /// Whether reading the text for this `usage`, this long after the start of
    /// the event, gives the same.
    fn is_for(&self, usage: &Usage, elapsed_ms: i32) -> bool {
        let has_transform = || self.segments.iter().any(|run| run.tags.has_transform);
        Arc::ptr_eq(&self.usage.style, &usage.style)
            && self.usage.banner == usage.banner
            && self.times.contains(&elapsed_ms)
            && (self.usage.duration_ms == usage.duration_ms || !has_transform())
    }
}

/// The texts of one script that were read last, but not those with a `\t` that
/// was under way. Of events with the same text in different styles, only the last
/// one is kept.
pub(super) struct ReadTexts(LimitedCache<String, ReadText>);

impl Default for ReadTexts {
    fn default() -> Self {
        Self(LimitedCache::new(MAX_BYTES))
    }
}

impl ReadTexts {
    /// The bytes that the texts take.
    pub(super) const fn kept_bytes(&self) -> usize {
        self.0.kept_bytes()
    }

    /// Drop texts if they take more than their limit, as is due between frames.
    pub(super) fn trim(&mut self) {
        self.0.trim();
    }

    /// Drop the texts used longest ago, so that this `share` of their memory is
    /// left.
    pub(super) fn drop_oldest(&mut self, share: f64) {
        self.0.drop_oldest(share);
    }

    /// Drop all texts, as for another script.
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    fn get(&mut self, text: &str, usage: &Usage, elapsed_ms: i32) -> Option<Segments> {
        let read = self.0.get(text)?;
        let is_same = read.is_for(usage, elapsed_ms);
        is_same.then(|| read.segments.iter().cloned().collect())
    }

    fn store(
        &mut self,
        text: &str,
        usage: Usage,
        times: RangeInclusive<i32>,
        segments: &[TextSegment],
    ) {
        if times.start() >= times.end() {
            return;
        }
        let read = ReadText {
            usage,
            times,
            segments: segments.to_vec(),
        };
        let size = size(text, segments);
        self.0.store(text.to_owned(), Arc::new(read), size);
    }
}

/// The memory that a `text` takes with its `segments`, whose own texts and
/// clips are parts of it, in bytes.
fn size(text: &str, segments: &[TextSegment]) -> usize {
    let tags = segments.iter().map(|segment| segment.tags.size());
    let read = size_of::<(String, ReadText)>() + size_of_val(segments);
    read + 2 * text.len() + tags.sum::<usize>()
}

#[cfg(test)]
mod tests {
    use super::super::SoftwarePipeline;
    use super::{read_segments, Arc, Event, Moment, OwnedStyle, ReadTexts, TagContext, Usage};

    fn usage(style: &Arc<OwnedStyle>, banner: bool, duration_ms: i32) -> Usage {
        Usage {
            style: Arc::clone(style),
            banner,
            duration_ms,
        }
    }

    /// Read `text` for an event of 1000 ms, `now_ms` after its start.
    fn store(texts: &mut ReadTexts, text: &str, style: &Arc<OwnedStyle>, now_ms: i32) {
        let context = TagContext {
            now_ms,
            duration_ms: 1000,
            ..TagContext::default()
        };
        let (segments, times) = read_segments(text, &context, false);
        texts.store(text, usage(style, false, 1000), times, &segments);
    }

    #[test]
    fn a_null_character_ends_a_text_in_each_frame() {
        let style = Arc::new(OwnedStyle::built_in());
        let event = Event {
            text: "one\0two",
            ..Event::default()
        };
        let moment = Moment {
            elapsed_ms: 0,
            duration_ms: 1000,
        };
        let mut pipeline = SoftwarePipeline::new();
        for is_kept in [false, true] {
            let usage = usage(&style, false, 1000);
            assert_eq!(pipeline.texts.get(event.text, &usage, 0).is_some(), is_kept);
            let segments = pipeline.read_text(&event, &style, moment, false);
            let texts: Vec<_> = segments.iter().map(|segment| &*segment.text).collect();
            assert_eq!(texts, ["one"]);
        }
    }

    #[test]
    fn a_text_is_kept_for_its_style_and_effect() {
        let styles = [(); 2].map(|()| Arc::new(OwnedStyle::built_in()));
        let mut texts = ReadTexts::default();
        store(&mut texts, r"{\i1}one{\b1}two", &styles[0], 0);
        let mut read = |text, style: usize, banner| {
            let segments = texts.get(text, &usage(&styles[style], banner, 9), 5)?;
            Some(segments.len())
        };
        assert_eq!(read(r"{\i1}one{\b1}two", 0, false), Some(2));
        assert_eq!(read(r"{\i1}one{\b1}two", 1, false), None);
        assert_eq!(read(r"{\i1}one{\b1}two", 0, true), None);
        assert_eq!(read(r"{\i1}one", 0, false), None);
    }

    /// At which of some times after the start of an event of this length `text`
    /// is the same as `now_ms` after that of an event of 1000 ms.
    fn kept_times(text: &str, now_ms: i32, duration_ms: i32) -> Vec<i32> {
        let style = Arc::new(OwnedStyle::built_in());
        let mut texts = ReadTexts::default();
        store(&mut texts, text, &style, now_ms);
        let usage = usage(&style, false, duration_ms);
        let times = [0, 199, 200, 300, 399, 400, 500, 999, 1000];
        let is_kept = |&time: &i32| texts.get(text, &usage, time).is_some();
        times.into_iter().filter(is_kept).collect()
    }

    #[test]
    fn a_text_is_kept_while_its_animations_stand_still() {
        let one = r"one{\t(200,400,\fs20)}two";
        assert_eq!(kept_times(one, 0, 1000), [0, 199]);
        assert!(kept_times(one, 200, 1000).is_empty());
        assert!(kept_times(one, 300, 1000).is_empty());
        let after = [400, 500, 999, 1000];
        assert_eq!(kept_times(one, 400, 1000), after);
        assert_eq!(kept_times(one, 999, 1000), after);
        let two = r"{\t(0,200,\fs20)}one{\t(400,500,\t(450,500,\fs9))}";
        assert!(kept_times(two, 100, 1000).is_empty());
        assert_eq!(kept_times(two, 300, 1000), [200, 300, 399]);
        let nested = r"{\t(400,500,\t(\fs9))}one";
        assert!(kept_times(nested, 300, 1000).is_empty());
        assert_eq!(
            kept_times(r"{\t(400,200,\fs20)}one", 300, 1000),
            [0, 199, 200, 300, 399]
        );
    }

    #[test]
    fn an_animation_can_take_as_long_as_its_event() {
        assert!(kept_times(r"{\t(\fs20)}one", 500, 1000).is_empty());
        assert_eq!(kept_times(r"{\t(\fs20)}one", 1000, 1000), [1000]);
        assert!(kept_times(r"{\t(\fs20)}one", 1000, 2000).is_empty());
        let all = kept_times(r"{\fad(9,9)\move(1,2,3,4)\k5}one", 500, 2000);
        assert_eq!(all.len(), 9);
    }

    #[test]
    fn what_is_kept_takes_no_more_than_its_limit() {
        let style = Arc::new(OwnedStyle::built_in());
        let mut texts = ReadTexts::default();
        for number in 0..200 {
            let text = [number.to_string(), "long ".repeat(20_000)].concat();
            store(&mut texts, &text, &style, 0);
            texts.trim();
            let kept = texts.kept_bytes();
            assert!((100_000..=super::MAX_BYTES).contains(&kept), "{kept}");
        }
    }
}
