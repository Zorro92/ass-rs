//! The karaoke tags `\k`, `\kf`, `\K`, `\ko` and `\kt`.

use crate::utils::{c_atof, to_i32};

/// Karaoke effects
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KaraokeStyle {
    /// The fill changes colour when the syllable starts (`\k`)
    Basic,
    /// The fill changes colour from one side to the other during the
    /// syllable (`\kf`)
    Fill,
    /// Like `Basic`, and the border appears when the syllable starts (`\ko`)
    Outline,
    /// Another name of `Fill` (`\K`)
    Sweep,
}

impl KaraokeStyle {
    /// Whether the colour moves across the text during the syllable.
    #[must_use]
    pub fn sweeps(self) -> bool {
        matches!(self, Self::Fill | Self::Sweep)
    }
}

/// What the karaoke tags before a character say about it, as libass reads
/// them. Times are in milliseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KaraokeData {
    /// The effect; `None` when only `\kt` was read
    pub style: Option<KaraokeStyle>,
    /// Length of the syllable
    pub duration_ms: i32,
    /// Time from the end of the syllable before to the start of this one
    pub skip_ms: i32,
    /// Whether `skip_ms` counts from the start of the event instead (`\kt`)
    pub from_event_start: bool,
}

impl KaraokeData {
    /// Read the karaoke tag `name`. A second syllable at the same place
    /// starts when the first one ends, which leaves the first one no text.
    pub(crate) fn apply(&mut self, name: &str, value: Option<&str>) {
        let style = match name {
            "kf" => KaraokeStyle::Fill,
            "K" => KaraokeStyle::Sweep,
            "ko" => KaraokeStyle::Outline,
            "kt" => {
                self.skip_ms = milliseconds(value, 0.0);
                self.duration_ms = 0;
                self.from_event_start = true;
                return;
            }
            _ => KaraokeStyle::Basic,
        };
        self.style = Some(style);
        self.skip_ms = self.skip_ms.wrapping_add(self.duration_ms);
        self.duration_ms = milliseconds(value, 100.0);
    }

    /// The karaoke of text that follows this syllable without a tag of its
    /// own: it starts when the syllable ends and takes no time.
    pub(crate) fn followed(self) -> Self {
        Self {
            skip_ms: self.skip_ms.wrapping_add(self.duration_ms),
            duration_ms: 0,
            ..self
        }
    }
}

/// A tag's time in centiseconds, or `default` without one, in milliseconds.
fn milliseconds(value: Option<&str>, default: f64) -> i32 {
    to_i32(value.map_or(default, c_atof) * 10.0)
}

#[cfg(test)]
mod tests {
    use super::{KaraokeData, KaraokeStyle};

    /// The state after tags, `""` standing for no value.
    fn read(tags: &[(&str, &str)]) -> KaraokeData {
        let mut karaoke = KaraokeData::default();
        for (name, value) in tags {
            karaoke.apply(name, Some(*value).filter(|value| !value.is_empty()));
        }
        karaoke
    }

    #[test]
    fn a_tag_gives_the_effect_and_the_time() {
        for (name, style) in [
            ("k", KaraokeStyle::Basic),
            ("kf", KaraokeStyle::Fill),
            ("K", KaraokeStyle::Sweep),
            ("ko", KaraokeStyle::Outline),
        ] {
            let expected = KaraokeData {
                style: Some(style),
                duration_ms: 255,
                ..KaraokeData::default()
            };
            assert_eq!(read(&[(name, "25.59")]), expected);
            assert_eq!(read(&[(name, "")]).duration_ms, 1000);
        }
    }

    #[test]
    fn a_second_syllable_waits_for_the_first() {
        let karaoke = read(&[("k", "10"), ("k", "20"), ("kf", "30")]);
        assert_eq!((karaoke.skip_ms, karaoke.duration_ms), (300, 300));
        assert_eq!(karaoke.style, Some(KaraokeStyle::Fill));
        assert!(!karaoke.from_event_start);
    }

    #[test]
    fn kt_drops_what_came_before_it() {
        let karaoke = read(&[("k", "10"), ("k", "20"), ("kt", "50"), ("ko", "5")]);
        assert_eq!((karaoke.skip_ms, karaoke.duration_ms), (500, 50));
        assert!(karaoke.from_event_start);
        let karaoke = read(&[("kt", "50"), ("kt", "")]);
        assert_eq!((karaoke.skip_ms, karaoke.style), (0, None));
    }

    #[test]
    fn text_after_a_syllable_starts_at_its_end() {
        let after = read(&[("kt", "20"), ("kf", "30")]).followed();
        assert_eq!((after.skip_ms, after.duration_ms), (500, 0));
        assert_eq!(after, after.followed());
    }
}
