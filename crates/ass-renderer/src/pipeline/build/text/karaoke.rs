//! Timing the karaoke syllables of an event, as libass's
//! `ass_process_karaoke_effects` does: run by run, so text that looks
//! different from the start of its syllable is not part of it.

use super::colors::RunColors;
use crate::pipeline::tag_processor::{KaraokeData, KaraokeStyle};
use crate::pipeline::TextEffect;

/// Gives the runs of an event their times, in the order of the text.
#[derive(Default)]
pub(super) struct KaraokeClock {
    /// The effect of the last karaoke tag, which later runs keep.
    effect: Option<KaraokeStyle>,
    /// When the next run starts, in milliseconds after the event's start.
    time_ms: i32,
}

impl KaraokeClock {
    /// Whether text with the karaoke `tags` starts a run even when it looks
    /// like the text before it. `\kt` alone does not.
    pub(super) fn starts_run(&self, tags: KaraokeData) -> bool {
        let is_new = |style| !self.effect.is_some_and(|effect| same_effect(effect, style));
        tags.duration_ms != 0 || tags.style.is_some_and(is_new)
    }

    /// The effect of the run that starts with `tags` and its times, counted
    /// from the start of the event. `None` before the first karaoke tag.
    pub(super) fn time_run(&mut self, tags: KaraokeData) -> Option<KaraokeData> {
        self.effect = tags.style.or(self.effect);
        let style = self.effect?;
        self.wait(tags);
        let run = KaraokeData {
            style: Some(style),
            skip_ms: self.time_ms,
            from_event_start: true,
            ..tags
        };
        self.time_ms = run.followed().skip_ms;
        Some(run)
    }

    /// Read `tags` in the middle of a run. They only move the next one.
    pub(super) fn wait(&mut self, tags: KaraokeData) {
        if self.effect.is_some() {
            let from = if tags.from_event_start {
                0
            } else {
                self.time_ms
            };
            self.time_ms = from.wrapping_add(tags.skip_ms);
        }
    }
}

fn same_effect(a: KaraokeStyle, b: KaraokeStyle) -> bool {
    a == b || (a.sweeps() && b.sweeps())
}

/// The effect of a run timed by [`KaraokeClock`], `now_ms` after the event's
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
