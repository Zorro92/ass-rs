//! Reading the texts of events, each only once if it can.
//!
//! Only a `\t` makes what the tags of an event say depend on the time, so what
//! was read of any other text is kept for the next frames.

use std::sync::Arc;

use ass_core::parser::Event;

use super::style::OwnedStyle;
use crate::cache::KeptBytes;
use crate::pipeline::tag_processor::TagContext;
use crate::pipeline::text_segmenter::{segment_text_with_tags, TextSegment};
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
    ) -> Vec<TextSegment> {
        let text = event.text.split('\0').next().unwrap_or_default();
        if let Some(segments) = self.texts.get(text, style, banner) {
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
        let segments = segment_text_with_tags(text, &context, banner);
        self.texts.store(text, style, banner, &segments);
        segments
    }
}

/// What was read of a text.
struct ReadText {
    /// The style of the event, in which its tags were read.
    style: Arc<OwnedStyle>,
    /// Whether the event is a banner.
    banner: bool,
    segments: Vec<TextSegment>,
}

/// The texts of one script that were read last and don't depend on the time.
/// Of events with the same text in different styles, only the last one is kept.
pub(super) struct ReadTexts(LimitedCache<String, ReadText>);

impl Default for ReadTexts {
    fn default() -> Self {
        Self(LimitedCache::new(MAX_BYTES))
    }
}

impl ReadTexts {
    /// The bytes that the texts take.
    pub(super) const fn kept_bytes(&self) -> KeptBytes {
        self.0.kept_bytes()
    }

    /// Drop texts if they take more than their limit, as is due between frames.
    pub(super) fn trim(&mut self) {
        self.0.trim();
    }

    /// Drop the texts that were not used since the last time.
    pub(super) fn drop_unused(&mut self) {
        self.0.drop_unused();
    }

    /// Drop all texts, as for another script.
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    fn get(
        &mut self,
        text: &str,
        style: &Arc<OwnedStyle>,
        banner: bool,
    ) -> Option<Vec<TextSegment>> {
        let read = self.0.get(text)?;
        let is_same = Arc::ptr_eq(&read.style, style) && read.banner == banner;
        is_same.then(|| read.segments.clone())
    }

    fn store(
        &mut self,
        text: &str,
        style: &Arc<OwnedStyle>,
        banner: bool,
        segments: &[TextSegment],
    ) {
        if segments.iter().any(|segment| segment.tags.has_transform) {
            return;
        }
        let read = ReadText {
            style: Arc::clone(style),
            banner,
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
    use super::{segment_text_with_tags, Arc, OwnedStyle, ReadTexts, TagContext};

    fn store(texts: &mut ReadTexts, text: &str, style: &Arc<OwnedStyle>, banner: bool) {
        let segments = segment_text_with_tags(text, &TagContext::default(), banner);
        texts.store(text, style, banner, &segments);
    }

    #[test]
    fn a_text_is_kept_for_its_style_and_effect() {
        let styles = [(); 2].map(|()| Arc::new(OwnedStyle::built_in()));
        let mut texts = ReadTexts::default();
        store(&mut texts, r"{\i1}one{\b1}two", &styles[0], false);
        let mut read = |text, style, banner| {
            let segments = texts.get(text, &styles[style], banner)?;
            Some(segments.len())
        };
        assert_eq!(read(r"{\i1}one{\b1}two", 0, false), Some(2));
        assert_eq!(read(r"{\i1}one{\b1}two", 1, false), None);
        assert_eq!(read(r"{\i1}one{\b1}two", 0, true), None);
        assert_eq!(read(r"{\i1}one", 0, false), None);
    }

    #[test]
    fn a_text_that_changes_with_the_time_is_not_kept() {
        let style = Arc::new(OwnedStyle::built_in());
        let mut texts = ReadTexts::default();
        store(&mut texts, r"one{\t(\fs20)}two{\fs30}", &style, false);
        assert_eq!(texts.kept_bytes().all, 0);
        store(
            &mut texts,
            r"{\fad(9,9)\move(1,2,3,4)\k5}one",
            &style,
            false,
        );
        assert!(texts.kept_bytes().all > 0);
        texts.clear();
        assert_eq!(texts.kept_bytes().all, 0);
    }

    #[test]
    fn what_is_kept_takes_no_more_than_its_limit() {
        let style = Arc::new(OwnedStyle::built_in());
        let mut texts = ReadTexts::default();
        for number in 0..200 {
            let text = [number.to_string(), "long ".repeat(20_000)].concat();
            store(&mut texts, &text, &style, false);
            texts.trim();
            let kept = texts.kept_bytes().all;
            assert!((100_000..=super::MAX_BYTES).contains(&kept), "{kept}");
        }
    }
}
