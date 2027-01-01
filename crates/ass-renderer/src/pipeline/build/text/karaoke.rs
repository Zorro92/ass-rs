//! Timing the karaoke syllables of an event, as libass's
//! `ass_process_karaoke_effects` does: run by run, so text that looks
//! different from the start of its syllable is not part of it, and neither is
//! text on a later line.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use core::iter;

use smallvec::SmallVec;

use super::colors::RunColors;
use super::directions::{place_of, text_of};
use super::trim::has_visible_text;
use crate::pipeline::tag_processor::{KaraokeData, KaraokeStyle};
use crate::pipeline::text_segmenter::{Segments, TextSegment};
use crate::pipeline::TextEffect;

/// The karaoke tags of an event, and the runs of its text that they and other
/// changes start.
#[derive(Default)]
pub(super) struct KaraokeTags {
    /// The tags before a character, with the place of that in the text.
    tags: Vec<(usize, KaraokeData)>,
    /// Where the runs start.
    starts: SmallVec<[usize; 2]>,
    /// The effect of the last tag that has one, which later runs keep.
    effect: Option<KaraokeStyle>,
    /// Where the text ends that was read.
    end: usize,
}

impl KaraokeTags {
    /// Read the next `segment` of the event. Returns whether it starts a run, which
    /// it can do even when it looks like the text before it. `\kt` alone does not.
    pub(super) fn read(&mut self, segment: &TextSegment, looks_alike: bool) -> bool {
        let tags = segment.tags.karaoke;
        let style = tags.and_then(|tags| tags.style);
        let is_new = |style| !self.effect.is_some_and(|effect| same_effect(effect, style));
        let has_time = tags.is_some_and(|tags| tags.duration_ms != 0);
        let starts = !looks_alike || has_time || style.is_some_and(is_new);
        if starts {
            self.starts.push(self.end);
        }
        self.tags.extend(tags.map(|tags| (self.end, tags)));
        self.effect = style.or(self.effect);
        self.end += text_of(segment).len();
        starts
    }

    /// Time the runs once the text is broken into `lines`, without the spaces at
    /// their ends. What is left of each starts a run of its own. The karaoke of a
    /// segment is then that of its run, whose times count from the start of the
    /// event, or `None` before the first karaoke tag.
    pub(super) fn time(&mut self, lines: &mut [Segments]) {
        if self.tags.is_empty() {
            return;
        }
        let visible = lines.iter().filter(|line| has_visible_text(line));
        let first = visible.filter_map(|line| line.first());
        self.starts.extend(first.map(start_of));
        self.starts.sort_unstable();
        self.starts.dedup();
        let runs = self.time_runs();
        for segment in lines.iter_mut().flatten() {
            let start = start_of(segment);
            let after = runs.partition_point(|(at, _)| *at <= start);
            let karaoke = runs[..after].last().and_then(|(_, run)| *run);
            if segment.tags.karaoke != karaoke {
                segment.tags_mut().karaoke = karaoke;
            }
        }
    }

    /// Where the letters are in the text of `segment` that come right after a tag
    /// with an effect.
    pub(super) fn letters_of(&self, segment: &TextSegment) -> Vec<usize> {
        let start = start_of(segment);
        let tags = self.tags.iter().filter(|(_, tags)| tags.style.is_some());
        tags.filter_map(|(at, _)| at.checked_sub(start))
            .take_while(|&letter| letter < segment.text.len())
            .collect()
    }

    /// Where each run starts in the text, and its effect if it has one.
    fn time_runs(&self) -> Vec<(usize, Option<KaraokeData>)> {
        let mut tags = self.tags.iter().copied().peekable();
        let mut clock = KaraokeClock::default();
        let ends = self.starts.iter().skip(1).copied();
        let runs = self.starts.iter().zip(ends.chain(iter::once(usize::MAX)));
        let time = |(&start, end)| {
            let own = tags.next_if(|(at, _)| *at == start);
            let own = own.map_or_else(KaraokeData::default, |(_, tags)| tags);
            while let Some((_, later)) = tags.next_if(|(at, _)| *at < end) {
                clock.wait(later);
            }
            (start, clock.time_run(own))
        };
        runs.map(time).collect()
    }
}

/// Where `segment` starts in the text of its event.
fn start_of(segment: &TextSegment) -> usize {
    let alone = || segment.text.range().start;
    place_of(segment).map_or_else(alone, |place| place.start)
}

/// Gives the runs of an event their times, in the order of the text. All times
/// are in milliseconds.
#[derive(Default)]
struct KaraokeClock {
    /// The effect of the last run that has one.
    effect: Option<KaraokeStyle>,
    /// When the next run starts, counted from the event's start.
    time_ms: i32,
    /// What the tags inside runs add to that after the next syllable.
    wait_ms: i32,
    /// Whether that counts from the event's start instead.
    is_reset: bool,
}

impl KaraokeClock {
    /// Read `tags` in the middle of a run. They only move the next one.
    fn wait(&mut self, tags: KaraokeData) {
        if tags.from_event_start {
            self.is_reset = true;
            self.wait_ms = 0;
        }
        self.wait_ms = self.wait_ms.wrapping_add(tags.skip_ms);
    }

    /// Time the run that starts with `tags`, after those in the middle of it.
    fn time_run(&mut self, tags: KaraokeData) -> Option<KaraokeData> {
        self.effect = tags.style.or(self.effect);
        let style = self.effect?;
        let from = if tags.from_event_start {
            0
        } else {
            self.time_ms
        };
        let run = KaraokeData {
            style: Some(style),
            skip_ms: from.wrapping_add(tags.skip_ms),
            from_event_start: true,
            ..tags
        };
        let end = if self.is_reset {
            0
        } else {
            run.skip_ms.wrapping_add(run.duration_ms)
        };
        self.time_ms = end.wrapping_add(self.wait_ms);
        (self.wait_ms, self.is_reset) = (0, false);
        Some(run)
    }
}

fn same_effect(a: KaraokeStyle, b: KaraokeStyle) -> bool {
    a == b || (a.sweeps() && b.sweeps())
}

/// The effect of a run that [`KaraokeTags`] timed, `now_ms` after the event's
/// start. Text that is not sung yet has the `unsung` colour of `colors`, and
/// with `\ko` no border. A sweep goes from left to right, so for text turned by
/// `\frz` to read from the right, `colors` change places and it goes backwards.
pub(super) fn karaoke_effect(
    run: KaraokeData,
    now_ms: i64,
    rotation_z: f64,
    colors: &mut RunColors,
) -> Option<TextEffect> {
    let style = run.style?;
    let elapsed = now_ms - i64::from(run.skip_ms);
    let duration = if style.sweeps() { run.duration_ms } else { 0 };
    let progress = if elapsed < 0 {
        f64::NEG_INFINITY
    } else if elapsed >= i64::from(duration) {
        f64::INFINITY
    } else {
        let sung = elapsed as f64 / f64::from(duration);
        let turned = rotation_z % 360.0;
        if turned > 90.0 && turned < 270.0 {
            core::mem::swap(&mut colors.fill, &mut colors.unsung);
            1.0 - sung
        } else {
            sung
        }
    };
    if style == KaraokeStyle::Outline && elapsed < 0 {
        colors.outline[3] = 0;
    }
    Some(TextEffect::Karaoke {
        progress,
        style: match style {
            KaraokeStyle::Basic => 0,
            KaraokeStyle::Fill => 1,
            KaraokeStyle::Outline => 2,
            KaraokeStyle::Sweep => 3,
        },
        secondary: colors.unsung,
    })
}
