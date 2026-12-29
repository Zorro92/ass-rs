//! Joining an event's text into runs that look the same, as libass's
//! `split_style_runs` divides it: a tag that changes nothing starts no run.
//! A run is shaped, swept and drawn as a whole.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

use super::super::OwnedStyle;
use super::border::{script_border, script_shadow};
use super::colors::run_palette;
use super::karaoke::KaraokeClock;
use super::reset_style::segment_style;
use super::types::TextDefaults;
use crate::pipeline::text_segmenter::TextSegment;

/// The properties a difference in which starts a new run.
#[derive(PartialEq)]
struct Look<'a> {
    family: &'a str,
    /// Size, stretch per axis and letter spacing.
    font: [f32; 4],
    weight: u16,
    /// Italic, underline and strikeout.
    flags: [bool; 3],
    colors: [[u8; 4]; 4],
    border: (f32, f32),
    shadow: (f32, f32),
    border_style: &'a str,
    /// `\blur` and `\be`.
    blur: [f32; 2],
    /// `\frx`, `\fry`, `\frz`, `\fax` and `\fay`.
    angles: [f32; 5],
}

impl<'a> Look<'a> {
    fn of(
        segment: &'a TextSegment,
        style: Option<&'a OwnedStyle>,
        defaults: &TextDefaults<'a>,
    ) -> Self {
        let tags = &segment.tags;
        let (font, format) = (&tags.font, &tags.formatting);
        Self {
            family: font.name.as_deref().unwrap_or(defaults.font_name),
            font: [
                font.size.unwrap_or(defaults.font_size_base),
                font.scale_x.unwrap_or(defaults.scale_x),
                font.scale_y.unwrap_or(defaults.scale_y),
                font.spacing.unwrap_or(defaults.spacing),
            ],
            weight: format.weight.unwrap_or(defaults.weight),
            flags: [
                format.italic.unwrap_or(defaults.italic),
                format.underline.unwrap_or(defaults.underline),
                format.strikeout.unwrap_or(defaults.strikeout),
            ],
            colors: run_palette(tags, defaults),
            border: script_border(tags, defaults),
            shadow: script_shadow(tags, defaults),
            border_style: style.map_or("", |style| style.border_style.trim()),
            blur: [format.blur, format.blur_edges].map(Option::unwrap_or_default),
            angles: [
                font.rotation_x,
                font.rotation_y,
                font.rotation_z,
                tags.shear_x,
                tags.shear_y,
            ]
            .map(Option::unwrap_or_default),
        }
    }
}

/// Join the neighbouring `segments` of an event (with `\t` animations
/// applied) that look the same and belong to one karaoke syllable, and time
/// the syllables. A run takes the tags of its first segment. A drawing is
/// always its own run.
pub(super) fn join_runs(
    segments: Vec<TextSegment>,
    style: Option<&OwnedStyle>,
    reset_styles: &[OwnedStyle],
    defaults: &TextDefaults,
) -> Vec<TextSegment> {
    let look = |segment| {
        Look::of(
            segment,
            segment_style(segment, reset_styles, style),
            defaults,
        )
    };
    let look_alike: Vec<bool> = segments
        .windows(2)
        .map(|pair| !pair.iter().any(TextSegment::is_drawing) && look(&pair[0]) == look(&pair[1]))
        .collect();

    let mut runs: Vec<TextSegment> = Vec::with_capacity(segments.len());
    let mut clock = KaraokeClock::default();
    let look_alike = core::iter::once(false).chain(look_alike);
    for (mut segment, looks_alike) in segments.into_iter().zip(look_alike) {
        let karaoke = segment.tags.karaoke.unwrap_or_default();
        let joins = looks_alike && !clock.starts_run(karaoke);
        if let Some(run) = runs.last_mut().filter(|_| joins) {
            run.text.push_str(&segment.text);
            run.end = segment.end;
            clock.wait(karaoke);
        } else {
            segment.tags.karaoke = clock.time_run(karaoke);
            runs.push(segment);
        }
    }
    runs
}
