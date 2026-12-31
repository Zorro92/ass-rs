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
